//! Agent configuration: one TOML file, validated before it is used.
//!
//! The file is the only way an operator changes the agent's behaviour. It is
//! read at start-up and re-read on a timer or on a service `ParamChange`
//! request, and every value is checked before it replaces a running value: a
//! half-valid file must never take the agent down or point it at a new path.
//!
//! ## Why paths are validated, not trusted
//!
//! The configuration lives in a directory only the service account and
//! administrators can write, but a compromised configuration is not the only
//! threat. A malformed file, a copy-paste mistake or a future feature that
//! accepts a path from elsewhere must not let the agent create or truncate a
//! file anywhere on the machine. The rule is therefore structural: the
//! configuration chooses **one data root**, and every file the agent writes is
//! derived from that root. A relative path is joined to it; an absolute path
//! must be inside it; `..` is rejected in both. See
//! [`AgentConfig::resolve_paths`].

use std::fs;
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use krida_core::presence::PresenceTiming;
use serde::{Deserialize, Serialize};

use crate::error::AgentError;

/// File name of the configuration inside the data directory.
pub const CONFIG_FILE_NAME: &str = "agent.toml";

/// Directory the agent stores its durable state in.
///
/// `%ProgramData%\KRIDA` on Windows. The installer creates it with an ACL that
/// excludes interactive users; the service account owns it.
#[must_use]
pub fn default_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        std::env::var_os("ProgramData").map_or_else(
            || PathBuf::from(r"C:\ProgramData\KRIDA"),
            |root| PathBuf::from(root).join("KRIDA"),
        )
    }
    #[cfg(not(windows))]
    {
        std::env::temp_dir().join("KRIDA")
    }
}

/// Default configuration file path.
#[must_use]
pub fn default_config_path() -> PathBuf {
    default_data_dir().join(CONFIG_FILE_NAME)
}

/// Minimum and maximum values accepted for the presence timings, in
/// milliseconds. They are wide enough for a test configuration and narrow
/// enough that a typo cannot disable a rule.
const MIN_SETTLE_MS: u64 = 100;
const MAX_SETTLE_MS: u64 = 60_000;
const MIN_SILENT_GRACE_MS: u64 = 1_000;
const MAX_SILENT_GRACE_MS: u64 = 600_000;

/// Log verbosity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    /// Everything, including per-callback detail.
    Trace,
    /// Development detail.
    Debug,
    /// Normal operation.
    Info,
    /// Recoverable problems.
    Warn,
    /// Failures worth waking an operator for.
    Error,
}

impl LogLevel {
    /// Stable label, also accepted by `tracing`'s filter parser.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trace => "trace",
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

/// Presence timings, expressed in milliseconds for the file format.
///
/// `Duration` has no TOML representation that an operator should have to write,
/// so the file uses integers and this type converts them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresenceConfig {
    /// Delay before an arrival is announced.
    pub arrival_settle_ms: u64,
    /// Delay before a notified removal is announced.
    pub removal_settle_ms: u64,
    /// Delay before a silent disappearance is announced.
    pub silent_disappearance_grace_ms: u64,
}

impl Default for PresenceConfig {
    fn default() -> Self {
        Self {
            arrival_settle_ms: 2_000,
            removal_settle_ms: 3_000,
            silent_disappearance_grace_ms: 15_000,
        }
    }
}

impl PresenceConfig {
    /// Converts to the domain timing value.
    #[must_use]
    pub const fn timing(self) -> PresenceTiming {
        PresenceTiming {
            arrival_settle: Duration::from_millis(self.arrival_settle_ms),
            removal_settle: Duration::from_millis(self.removal_settle_ms),
            silent_disappearance_grace: Duration::from_millis(self.silent_disappearance_grace_ms),
        }
    }
}

/// Bounds on the durable outbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutboxConfig {
    /// Maximum number of queued events before eviction starts.
    pub max_events: usize,
    /// Maximum age of a low-value event before it is purged.
    pub max_age_days: u32,
}

impl Default for OutboxConfig {
    fn default() -> Self {
        Self {
            max_events: 50_000,
            max_age_days: 30,
        }
    }
}

/// Health sampling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HealthConfig {
    /// Seconds between samples.
    pub sample_secs: u64,
    /// Log a warning when a fixed disk has less than this percentage free.
    pub disk_warn_free_percent: u8,
}

impl Default for HealthConfig {
    fn default() -> Self {
        Self {
            sample_secs: 60,
            disk_warn_free_percent: 10,
        }
    }
}

/// Structured log output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoggingConfig {
    /// Minimum level written.
    pub level: LogLevel,
    /// Directory for rotated logs, relative to the data directory or inside it.
    pub directory: PathBuf,
    /// Number of daily files retained.
    pub max_files: usize,
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            level: LogLevel::Info,
            directory: PathBuf::from("logs"),
            max_files: 14,
        }
    }
}

/// Service behaviour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceConfig {
    /// Seconds between configuration file checks.
    pub reload_secs: u64,
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self { reload_secs: 30 }
    }
}

/// The agent's configuration file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentConfig {
    /// Root for every file the agent writes.
    pub data_dir: PathBuf,
    /// Presence timings.
    #[serde(default)]
    pub presence: PresenceConfig,
    /// Outbox bounds.
    #[serde(default)]
    pub outbox: OutboxConfig,
    /// Health sampling.
    #[serde(default)]
    pub health: HealthConfig,
    /// Logging.
    #[serde(default)]
    pub logging: LoggingConfig,
    /// Service timers.
    #[serde(default)]
    pub service: ServiceConfig,
    /// The venue server this agent reports to.
    #[serde(default)]
    pub server: ServerConfig,
}

/// Connection to the venue server.
///
/// An empty [`ServerConfig::url`] means "no transport": the agent monitors and
/// queues, which is the Stage 03 behaviour and the only useful mode on a machine
/// that has not been provisioned yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerConfig {
    /// Base URL of the server, for example `https://krida.lan:8443`.
    pub url: String,
    /// The venue CA certificate. The agent trusts this and nothing else.
    #[serde(default)]
    pub ca_cert: Option<PathBuf>,
    /// One-time enrolment token. Needed only until a credential exists; an
    /// operator deletes it afterwards.
    #[serde(default)]
    pub enrollment_token: Option<String>,
    /// The name the fleet should show for this PC.
    ///
    /// Defaults to the machine's host name. It exists because a provisioned
    /// image cannot always choose its own host name, and because the load
    /// simulator runs many agents on one host and must label them distinctly.
    /// The server records what is reported and never reuses it as an identity.
    #[serde(default)]
    pub machine_name: Option<String>,
    /// Source address the HTTP client binds to, when one is wanted.
    ///
    /// A venue agent leaves this unset and the operating system picks the
    /// interface. The load simulator sets a distinct loopback address per
    /// simulated PC so the server sees one address per machine, as it would on
    /// a LAN, instead of putting a hundred machines behind one budget.
    #[serde(default)]
    pub local_address: Option<String>,
    /// Seconds between heartbeats.
    #[serde(default = "default_heartbeat_secs")]
    pub heartbeat_secs: u64,
    /// Per-request timeout in seconds.
    ///
    /// Bounds how long the monitoring loop can be held up by one call, which is
    /// why it is a fraction of the heartbeat interval.
    #[serde(default = "default_request_timeout_secs")]
    pub request_timeout_secs: u64,
    /// Events per upload batch.
    #[serde(default = "default_batch_size")]
    pub batch_size: usize,
    /// First retry delay after a network failure, in seconds.
    #[serde(default = "default_retry_base_secs")]
    pub retry_base_secs: u64,
    /// Ceiling for the retry delay, in seconds.
    #[serde(default = "default_retry_max_secs")]
    pub retry_max_secs: u64,
    /// Replace the credential once it is this old, in hours.
    ///
    /// Rotation bounds the value of a credential copied off a machine: the copy
    /// stops working at the next rotation, and the real agent is not interrupted
    /// because it receives the replacement itself.
    #[serde(default = "default_rotate_after_hours")]
    pub rotate_after_hours: u64,
}

const fn default_heartbeat_secs() -> u64 {
    15
}

const fn default_request_timeout_secs() -> u64 {
    5
}

const fn default_batch_size() -> usize {
    50
}

const fn default_retry_base_secs() -> u64 {
    2
}

const fn default_retry_max_secs() -> u64 {
    300
}

const fn default_rotate_after_hours() -> u64 {
    24 * 30
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            url: String::new(),
            ca_cert: None,
            enrollment_token: None,
            machine_name: None,
            local_address: None,
            heartbeat_secs: default_heartbeat_secs(),
            request_timeout_secs: default_request_timeout_secs(),
            batch_size: default_batch_size(),
            retry_base_secs: default_retry_base_secs(),
            retry_max_secs: default_retry_max_secs(),
            rotate_after_hours: default_rotate_after_hours(),
        }
    }
}

impl ServerConfig {
    /// Whether the agent should talk to a server at all.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        !self.url.trim().is_empty()
    }

    /// Checks the connection settings.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Config`] naming the first invalid value.
    pub fn validate(&self) -> Result<(), AgentError> {
        if !self.is_enabled() {
            return Ok(());
        }

        let url = self.url.trim();
        let loopback = url.starts_with("http://127.0.0.1")
            || url.starts_with("http://localhost")
            || url.starts_with("http://[::1]");

        if !url.starts_with("https://") && !loopback {
            return Err(AgentError::Config(
                "server.url must be an https:// URL (http:// is accepted only for loopback)"
                    .to_owned(),
            ));
        }

        if self.ca_cert.is_none() {
            return Err(AgentError::Config(
                "server.ca_cert is required: the agent trusts the venue CA and nothing else"
                    .to_owned(),
            ));
        }

        if let Some(raw) = &self.local_address
            && raw.parse::<std::net::IpAddr>().is_err()
        {
            return Err(AgentError::Config(format!(
                "server.local_address must be an IP address, got {raw:?}"
            )));
        }

        check_range("server.heartbeat_secs", self.heartbeat_secs, 5, 3_600)?;
        check_range(
            "server.request_timeout_secs",
            self.request_timeout_secs,
            1,
            60,
        )?;
        if self.request_timeout_secs >= self.heartbeat_secs {
            return Err(AgentError::Config(
                "server.request_timeout_secs must be shorter than server.heartbeat_secs: one \
                 stalled call may not consume a whole heartbeat interval"
                    .to_owned(),
            ));
        }
        check_range(
            "server.batch_size",
            u64::try_from(self.batch_size).unwrap_or(u64::MAX),
            1,
            500,
        )?;
        check_range("server.retry_base_secs", self.retry_base_secs, 1, 60)?;
        check_range("server.retry_max_secs", self.retry_max_secs, 1, 3_600)?;
        if self.retry_max_secs < self.retry_base_secs {
            return Err(AgentError::Config(
                "server.retry_max_secs must not be shorter than server.retry_base_secs".to_owned(),
            ));
        }
        check_range(
            "server.rotate_after_hours",
            self.rotate_after_hours,
            1,
            8_760,
        )?;
        Ok(())
    }
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            data_dir: default_data_dir(),
            presence: PresenceConfig::default(),
            outbox: OutboxConfig::default(),
            health: HealthConfig::default(),
            logging: LoggingConfig::default(),
            service: ServiceConfig::default(),
            server: ServerConfig::default(),
        }
    }
}

/// Every path the runtime writes, derived from [`AgentConfig::data_dir`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPaths {
    /// Root for all state.
    pub data_dir: PathBuf,
    /// redb outbox file.
    pub outbox_db: PathBuf,
    /// Rotated log directory.
    pub log_dir: PathBuf,
    /// Latest health sample.
    pub health_file: PathBuf,
    /// Clean-shutdown marker used to detect a crash on the next start.
    pub shutdown_marker: PathBuf,
    /// DPAPI-sealed agent credential, once the PC is enrolled.
    pub credential_file: PathBuf,
}

impl AgentConfig {
    /// Reads and validates a configuration file.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Io`] when the file cannot be read,
    /// [`AgentError::Config`] when the TOML is malformed or a value is outside
    /// its accepted range.
    pub fn load(path: &Path) -> Result<Self, AgentError> {
        let text = fs::read_to_string(path).map_err(|error| {
            AgentError::Config(format!(
                "cannot read configuration {}: {error}",
                path.display()
            ))
        })?;
        let config: Self = toml::from_str(&text).map_err(|error| {
            AgentError::Config(format!("invalid configuration {}: {error}", path.display()))
        })?;
        config.validate()?;
        Ok(config)
    }

    /// Serialises and replaces a configuration file atomically.
    ///
    /// A crash between writing and renaming leaves the previous file intact;
    /// there is no state in which the file is half-written.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Config`] when the value does not validate and
    /// [`AgentError::Io`] when the file cannot be written.
    pub fn save(&self, path: &Path) -> Result<(), AgentError> {
        self.validate()?;
        let text = toml::to_string_pretty(self)
            .map_err(|error| AgentError::Config(format!("cannot encode configuration: {error}")))?;
        write_atomic(path, text.as_bytes())?;
        Ok(())
    }

    /// Checks every value and every path relationship.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Config`] naming the first invalid value.
    pub fn validate(&self) -> Result<(), AgentError> {
        let presence = self.presence;
        check_range(
            "presence.arrival_settle_ms",
            presence.arrival_settle_ms,
            MIN_SETTLE_MS,
            MAX_SETTLE_MS,
        )?;
        check_range(
            "presence.removal_settle_ms",
            presence.removal_settle_ms,
            MIN_SETTLE_MS,
            MAX_SETTLE_MS,
        )?;
        check_range(
            "presence.silent_disappearance_grace_ms",
            presence.silent_disappearance_grace_ms,
            MIN_SILENT_GRACE_MS,
            MAX_SILENT_GRACE_MS,
        )?;
        if presence.silent_disappearance_grace_ms < presence.removal_settle_ms {
            return Err(AgentError::Config(
                "presence.silent_disappearance_grace_ms must not be shorter than \
                 presence.removal_settle_ms"
                    .to_owned(),
            ));
        }

        check_range(
            "outbox.max_events",
            u64::try_from(self.outbox.max_events).unwrap_or(u64::MAX),
            100,
            500_000,
        )?;
        check_range(
            "outbox.max_age_days",
            u64::from(self.outbox.max_age_days),
            1,
            365,
        )?;
        check_range("health.sample_secs", self.health.sample_secs, 10, 3_600)?;
        check_range(
            "health.disk_warn_free_percent",
            u64::from(self.health.disk_warn_free_percent),
            1,
            50,
        )?;
        check_range("service.reload_secs", self.service.reload_secs, 5, 3_600)?;
        self.server.validate()?;
        check_range(
            "logging.max_files",
            u64::try_from(self.logging.max_files).unwrap_or(u64::MAX),
            1,
            365,
        )?;

        self.resolve_paths().map(|_| ())
    }

    /// Resolves and validates every path derived from `data_dir`.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Config`] when `data_dir` is relative, contains
    /// `..`, is a drive root, or when the log directory escapes it.
    pub fn resolve_paths(&self) -> Result<ResolvedPaths, AgentError> {
        let data_dir = checked_data_dir(&self.data_dir)?;
        let log_dir = resolve_under(&data_dir, &self.logging.directory, "logging.directory")?;

        Ok(ResolvedPaths {
            outbox_db: data_dir.join("outbox.redb"),
            health_file: data_dir.join("health.json"),
            shutdown_marker: data_dir.join("clean-shutdown"),
            credential_file: data_dir.join("credential.bin"),
            log_dir,
            data_dir,
        })
    }

    /// Converts the configured limits into outbox limits.
    #[must_use]
    pub fn outbox_limits(&self) -> crate::outbox::OutboxLimits {
        crate::outbox::OutboxLimits {
            max_events: self.outbox.max_events,
            max_age: Duration::from_secs(u64::from(self.outbox.max_age_days) * 86_400),
        }
    }
}

fn check_range(name: &str, value: u64, min: u64, max: u64) -> Result<(), AgentError> {
    if value < min || value > max {
        return Err(AgentError::Config(format!(
            "{name} = {value} is outside the accepted range {min}..={max}"
        )));
    }
    Ok(())
}

/// Rejects a data directory that could resolve somewhere unintended.
fn checked_data_dir(path: &Path) -> Result<PathBuf, AgentError> {
    if !path.is_absolute() {
        return Err(AgentError::Config(format!(
            "data_dir must be an absolute path, got {}",
            path.display()
        )));
    }
    if path
        .components()
        .any(|part| matches!(part, Component::ParentDir))
    {
        return Err(AgentError::Config(format!(
            "data_dir must not contain '..': {}",
            path.display()
        )));
    }
    // A drive root or `/` has no parent; writing the outbox there would put
    // state next to unrelated files instead of in a directory of its own.
    if path.parent().is_none() {
        return Err(AgentError::Config(format!(
            "data_dir must name a directory below a root, got {}",
            path.display()
        )));
    }
    Ok(path.to_path_buf())
}

/// Resolves `candidate` against `root` and refuses to leave it.
fn resolve_under(root: &Path, candidate: &Path, field: &str) -> Result<PathBuf, AgentError> {
    if candidate
        .components()
        .any(|part| matches!(part, Component::ParentDir))
    {
        return Err(AgentError::Config(format!(
            "{field} must not contain '..': {}",
            candidate.display()
        )));
    }

    let resolved = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        root.join(candidate)
    };

    if !resolved.starts_with(root) {
        return Err(AgentError::Config(format!(
            "{field} must stay inside data_dir ({}): {}",
            root.display(),
            resolved.display()
        )));
    }
    Ok(resolved)
}

/// Writes `bytes` to `path` through a sibling temporary file.
///
/// The temporary file is in the same directory, so the rename is atomic on the
/// same volume. It is removed on failure; a crash leaves either the old file or
/// the new one, never a partial one.
///
/// # Errors
///
/// Returns an [`std::io::Error`] when the file cannot be written, synced or
/// renamed.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    let parent = path.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "atomic write target has no parent directory",
        )
    })?;
    let file_name = path.file_name().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "atomic write target has no file name",
        )
    })?;
    let mut temporary = file_name.to_os_string();
    temporary.push(format!(".tmp-{}", std::process::id()));
    let temporary = parent.join(temporary);

    let result = (|| {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "krida-config-{}-{}-{id}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or_default()
            ));
            fs::create_dir_all(&path).expect("temp dir");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn config_in(dir: &Path) -> AgentConfig {
        AgentConfig {
            data_dir: dir.to_path_buf(),
            ..AgentConfig::default()
        }
    }

    #[test]
    fn defaults_are_valid_and_inside_the_data_directory() {
        let temp = TempDir::new();
        let config = config_in(temp.path());
        config.validate().expect("defaults must validate");
        let paths = config.resolve_paths().expect("paths");
        assert!(paths.outbox_db.starts_with(temp.path()));
        assert!(paths.log_dir.starts_with(temp.path()));
        assert!(paths.health_file.starts_with(temp.path()));
    }

    #[test]
    fn a_relative_data_directory_is_rejected() {
        let config = AgentConfig {
            data_dir: PathBuf::from(r"relative\data"),
            ..AgentConfig::default()
        };
        let error = config.validate().expect_err("must reject");
        assert!(error.to_string().contains("absolute"));
    }

    #[test]
    fn a_parent_component_in_data_dir_is_rejected() {
        let config = AgentConfig {
            data_dir: PathBuf::from(r"C:\ProgramData\KRIDA\..\..\Windows"),
            ..AgentConfig::default()
        };
        let error = config.validate().expect_err("must reject");
        assert!(error.to_string().contains(".."));
    }

    #[test]
    fn a_log_directory_outside_the_data_root_is_rejected() {
        let temp = TempDir::new();
        let mut config = config_in(temp.path());
        config.logging.directory = PathBuf::from(r"C:\Windows\Logs");
        let error = config.validate().expect_err("must reject");
        assert!(error.to_string().contains("inside data_dir"));
    }

    #[test]
    fn a_relative_log_directory_is_joined_to_the_data_root() {
        let temp = TempDir::new();
        let config = config_in(temp.path());
        let paths = config.resolve_paths().expect("paths");
        assert_eq!(paths.log_dir, temp.path().join("logs"));
    }

    #[test]
    fn an_unknown_field_is_a_parse_error_not_a_silent_default() {
        let temp = TempDir::new();
        let path = temp.path().join("agent.toml");
        fs::write(
            &path,
            format!(
                "data_dir = '{}'\nunknown_setting = true\n",
                temp.path().display()
            ),
        )
        .expect("write");
        let error = AgentConfig::load(&path).expect_err("must reject");
        assert!(error.to_string().contains("unknown"));
    }

    #[test]
    fn out_of_range_presence_timings_are_rejected() {
        let temp = TempDir::new();
        let mut config = config_in(temp.path());
        config.presence.removal_settle_ms = 0;
        let error = config.validate().expect_err("must reject");
        assert!(error.to_string().contains("removal_settle_ms"));
    }

    #[test]
    fn the_silent_grace_must_not_be_shorter_than_the_removal_settle() {
        let temp = TempDir::new();
        let mut config = config_in(temp.path());
        config.presence.removal_settle_ms = 10_000;
        config.presence.silent_disappearance_grace_ms = 5_000;
        let error = config.validate().expect_err("must reject");
        assert!(error.to_string().contains("silent_disappearance_grace_ms"));
    }

    #[test]
    fn an_outbox_cap_below_the_floor_is_rejected() {
        let temp = TempDir::new();
        let mut config = config_in(temp.path());
        config.outbox.max_events = 10;
        let error = config.validate().expect_err("must reject");
        assert!(error.to_string().contains("max_events"));
    }

    #[test]
    fn saving_and_loading_round_trips() {
        let temp = TempDir::new();
        let config = config_in(temp.path());
        let path = temp.path().join(CONFIG_FILE_NAME);
        config.save(&path).expect("save");
        let loaded = AgentConfig::load(&path).expect("load");
        assert_eq!(config, loaded);
    }

    #[test]
    fn saving_replaces_an_existing_file_without_leaving_a_temporary() {
        let temp = TempDir::new();
        let path = temp.path().join(CONFIG_FILE_NAME);
        let mut config = config_in(temp.path());
        config.save(&path).expect("first save");
        config.outbox.max_events = 12_345;
        config.save(&path).expect("second save");

        let loaded = AgentConfig::load(&path).expect("load");
        assert_eq!(loaded.outbox.max_events, 12_345);
        let temporary = fs::read_dir(temp.path())
            .expect("read dir")
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp-"))
            .count();
        assert_eq!(temporary, 0, "temporary file must be renamed or removed");
    }

    #[test]
    fn a_malformed_local_address_is_rejected_and_a_valid_one_accepted() {
        let temp = TempDir::new();
        let mut config = config_in(temp.path());
        config.server.url = "https://127.0.0.1:8443".to_owned();
        config.server.ca_cert = Some(temp.path().join("venue-ca.pem"));
        config.server.local_address = Some("not-an-ip".to_owned());
        let error = config.validate().expect_err("must reject");
        assert!(error.to_string().contains("local_address"));

        config.server.local_address = Some("127.0.0.7".to_owned());
        config.validate().expect("a loopback address is valid");
    }

    #[test]
    fn a_machine_name_override_round_trips_through_the_file() {
        let temp = TempDir::new();
        let mut config = config_in(temp.path());
        config.server.url = "https://127.0.0.1:8443".to_owned();
        config.server.ca_cert = Some(temp.path().join("venue-ca.pem"));
        config.server.machine_name = Some("SIM-042".to_owned());
        let path = temp.path().join(CONFIG_FILE_NAME);
        config.save(&path).expect("save");
        let loaded = AgentConfig::load(&path).expect("load");
        assert_eq!(loaded.server.machine_name.as_deref(), Some("SIM-042"));
        assert!(loaded.server.local_address.is_none());
    }

    #[test]
    #[cfg(windows)]
    fn the_shipped_example_is_valid() {
        let text = include_str!("../agent.toml.example");
        let config: AgentConfig = toml::from_str(text).expect("example must parse");
        config.validate().expect("example must validate");
    }
}
