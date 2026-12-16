//! Agent/server wire protocol.
//!
//! Every request carries an explicit protocol version and is validated before any
//! field is trusted. A version mismatch is a hard refusal rather than a best-effort
//! parse: an agent that speaks a newer contract could otherwise write data the
//! server will misinterpret, which is worse than a clear failure.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::error::{KridaError, Result, validate_text};
use crate::event::DeviceEvent;
use crate::ids::PcId;
use crate::meta::{MAX_PROTOCOL_VERSION, MIN_PROTOCOL_VERSION};

/// Maximum accepted machine name length.
pub const MAX_MACHINE_NAME: usize = 64;
/// Maximum accepted OS description length.
pub const MAX_OS_VERSION: usize = 128;
/// Maximum accepted agent version length.
pub const MAX_AGENT_VERSION: usize = 32;
/// Largest plausible byte count in a host sample (1 PiB).
///
/// A machine cannot report more than this as installed memory or disk capacity;
/// a value above it is a parsing or arithmetic error on the agent, and storing
/// it would break every percentage derived from it.
pub const MAX_SAMPLE_BYTES: u64 = 1 << 50;
/// Minimum accepted enrolment token length.
pub const MIN_TOKEN_LENGTH: usize = 16;
/// Maximum accepted enrolment token length.
pub const MAX_TOKEN_LENGTH: usize = 512;

/// Checks that a peer's protocol version is inside this build's window.
///
/// # Errors
///
/// Returns [`KridaError::UnsupportedProtocol`] when it is not.
pub fn check_protocol(version: u16) -> Result<()> {
    if version < MIN_PROTOCOL_VERSION || version > MAX_PROTOCOL_VERSION {
        return Err(KridaError::UnsupportedProtocol {
            got: version,
            min: MIN_PROTOCOL_VERSION,
            max: MAX_PROTOCOL_VERSION,
        });
    }
    Ok(())
}

/// Sent once, by an unprovisioned agent, to exchange an enrolment token for a credential.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisterRequest {
    /// Protocol version the agent speaks.
    pub protocol_version: u16,
    /// One-time enrolment token issued by the operator.
    pub enrollment_token: String,
    /// The PC's hostname.
    pub machine_name: String,
    /// Operating system description.
    pub os_version: String,
    /// Agent build version.
    pub agent_version: String,
}

impl RegisterRequest {
    /// Validates every field before the token is looked up.
    ///
    /// Token length is checked here so that a malformed request is rejected without
    /// touching the database.
    ///
    /// # Errors
    ///
    /// Returns a typed error describing the first invalid field.
    pub fn validate(&self) -> Result<()> {
        check_protocol(self.protocol_version)?;
        let token = self.enrollment_token.trim();
        if token.len() < MIN_TOKEN_LENGTH || token.len() > MAX_TOKEN_LENGTH {
            return Err(KridaError::OutOfRange {
                field: "enrollment_token",
            });
        }
        validate_text("machine_name", &self.machine_name, MAX_MACHINE_NAME)?;
        validate_text("os_version", &self.os_version, MAX_OS_VERSION)?;
        validate_text("agent_version", &self.agent_version, MAX_AGENT_VERSION)?;
        Ok(())
    }
}

/// Returned on successful enrolment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisterResponse {
    /// The PC record that now exists.
    pub pc_id: PcId,
    /// Bearer secret the agent must present on every later request.
    pub credential: String,
    /// Protocol version the server will speak.
    pub protocol_version: u16,
    /// How often the agent should heartbeat, in seconds.
    pub heartbeat_interval_secs: u32,
}

/// Periodic liveness and health report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeartbeatRequest {
    /// Protocol version the agent speaks.
    pub protocol_version: u16,
    /// Agent build version.
    pub agent_version: String,
    /// Seconds since the agent process started.
    pub uptime_secs: u64,
    /// Devices the agent currently sees.
    pub device_count: u32,
    /// Events still waiting in the outbox.
    pub outbox_depth: u32,
    /// The most recent host sample, when the agent has one.
    ///
    /// Optional and additive: an agent that predates the sample simply omits it,
    /// and the server records liveness without recording history. The field is
    /// skipped when absent so the existing wire shape is unchanged for those
    /// agents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health: Option<HealthSample>,
}

/// One host sample as the agent measured it.
///
/// This is the *historical* sample, distinct from the liveness fields in the
/// heartbeat: those answer "is the agent alive now", these answer "what was this
/// machine doing at that moment". Values are validated against their physical
/// domain before the server stores them, because a chart drawn from a negative
/// CPU percentage or a memory figure larger than the installed RAM is worse than
/// no chart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HealthSample {
    /// When the agent took the sample, in UTC.
    #[serde(with = "crate::timestamp::rfc3339")]
    pub sampled_at: OffsetDateTime,
    /// CPU utilisation since the previous sample, in percent.
    pub cpu_percent: f32,
    /// Resident memory in use, in bytes.
    pub memory_used_bytes: u64,
    /// Installed memory, in bytes.
    pub memory_total_bytes: u64,
    /// Sum of all disk capacities, in bytes.
    pub disk_total_bytes: u64,
    /// Sum of all disk space available, in bytes.
    pub disk_available_bytes: u64,
}

impl HealthSample {
    /// Validates the sample's physical domain.
    ///
    /// # Errors
    ///
    /// Returns [`KridaError::OutOfRange`] for a CPU percentage that is not a
    /// finite number in `0..=100`, for used memory above installed memory, or for
    /// a byte count no machine could report.
    pub fn validate(&self) -> Result<()> {
        if !self.cpu_percent.is_finite() || !(0.0..=100.0).contains(&self.cpu_percent) {
            return Err(KridaError::OutOfRange {
                field: "health.cpu_percent",
            });
        }
        if self.memory_total_bytes > MAX_SAMPLE_BYTES
            || self.memory_used_bytes > self.memory_total_bytes
        {
            return Err(KridaError::OutOfRange {
                field: "health.memory_used_bytes",
            });
        }
        if self.disk_total_bytes > MAX_SAMPLE_BYTES
            || self.disk_available_bytes > self.disk_total_bytes
        {
            return Err(KridaError::OutOfRange {
                field: "health.disk_available_bytes",
            });
        }
        Ok(())
    }

    /// Memory in use as a percentage of installed memory, or `None` when the
    /// machine reports no memory.
    #[must_use]
    pub fn memory_used_percent(&self) -> Option<f32> {
        if self.memory_total_bytes == 0 {
            return None;
        }
        Some(self.memory_used_bytes as f32 / self.memory_total_bytes as f32 * 100.0)
    }

    /// Disk space available as a percentage of total capacity, or `None` when the
    /// machine reports no disks.
    #[must_use]
    pub fn disk_free_percent(&self) -> Option<f32> {
        if self.disk_total_bytes == 0 {
            return None;
        }
        Some(self.disk_available_bytes as f32 / self.disk_total_bytes as f32 * 100.0)
    }
}

impl HeartbeatRequest {
    /// Validates the heartbeat.
    ///
    /// # Errors
    ///
    /// Returns [`KridaError::UnsupportedProtocol`] on a version mismatch,
    /// [`KridaError::FieldTooLong`] for an implausible agent version, or the
    /// sample's own validation error when a host sample is attached.
    pub fn validate(&self) -> Result<()> {
        check_protocol(self.protocol_version)?;
        validate_text("agent_version", &self.agent_version, MAX_AGENT_VERSION)?;
        if let Some(health) = &self.health {
            health.validate()?;
        }
        Ok(())
    }
}

/// Server acknowledgement of a heartbeat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeartbeatResponse {
    /// Server clock, so the agent can detect drift without trusting its own.
    #[serde(with = "crate::timestamp::rfc3339")]
    pub server_time: OffsetDateTime,
    /// Seconds until the next heartbeat.
    pub next_heartbeat_secs: u32,
    /// The customer session on this PC, when there is one.
    ///
    /// Optional and additive, like the health sample on the request: an agent
    /// that predates sessions ignores it, and the server omits it when the
    /// machine is not rented. It exists for the agent to *display* — there is no
    /// restriction to apply, and the agent has no code path that could apply one
    /// (D-010).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionNotice>,
}

/// What the server tells a machine about the session running on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionNotice {
    /// Whether the venue's disconnection policy has warned about this session.
    pub state: SessionNoticeState,
    /// The label the front desk gave the customer.
    pub customer: String,
    /// When the rental started.
    #[serde(with = "crate::timestamp::rfc3339")]
    pub started_at: OffsetDateTime,
    /// When the rental is booked to end, when the venue books time slots.
    #[serde(
        default,
        with = "crate::timestamp::option",
        skip_serializing_if = "Option::is_none"
    )]
    pub ends_at: Option<OffsetDateTime>,
}

/// How urgent the notice is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionNoticeState {
    /// The session is running normally.
    Active,
    /// The server has warned that this machine stopped reporting.
    Warning,
}

impl SessionNoticeState {
    /// Canonical wire code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Warning => "warning",
        }
    }
}

/// A batch of events uploaded by an agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventBatchRequest {
    /// Protocol version the agent speaks.
    pub protocol_version: u16,
    /// Events, in the order they occurred.
    pub events: Vec<DeviceEvent>,
}

/// Per-batch ingestion outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventBatchResponse {
    /// Events stored.
    pub accepted: usize,
    /// Events already present and therefore ignored.
    pub duplicates: usize,
    /// Events rejected as invalid.
    pub rejected: usize,
}

/// The single error shape every endpoint returns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiError {
    /// Stable machine-readable code, for example `permission_denied`.
    pub code: String,
    /// Human-readable explanation, safe to display.
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meta::PROTOCOL_VERSION;

    fn request() -> RegisterRequest {
        RegisterRequest {
            protocol_version: PROTOCOL_VERSION,
            enrollment_token: "a".repeat(32),
            machine_name: "PC-01".to_owned(),
            os_version: "Windows 11 Pro 24H2".to_owned(),
            agent_version: "0.1.0".to_owned(),
        }
    }

    #[test]
    fn a_valid_registration_passes() {
        assert!(request().validate().is_ok());
    }

    #[test]
    fn protocol_version_is_enforced_first() {
        let mut bad = request();
        bad.protocol_version = MAX_PROTOCOL_VERSION + 1;
        let error = bad.validate().expect_err("must reject");
        assert_eq!(error.code(), "unsupported_protocol");
    }

    #[test]
    fn short_and_oversized_tokens_are_rejected() {
        let mut short = request();
        short.enrollment_token = "abc".to_owned();
        assert!(short.validate().is_err());

        let mut long = request();
        long.enrollment_token = "a".repeat(MAX_TOKEN_LENGTH + 1);
        assert!(long.validate().is_err());
    }

    #[test]
    fn machine_name_must_not_be_blank() {
        let mut bad = request();
        bad.machine_name = "   ".to_owned();
        assert_eq!(bad.validate().expect_err("reject").code(), "field_empty");
    }

    #[test]
    fn heartbeat_rejects_a_future_protocol() {
        let heartbeat = HeartbeatRequest {
            protocol_version: 99,
            agent_version: "0.1.0".to_owned(),
            uptime_secs: 1,
            device_count: 0,
            outbox_depth: 0,
            health: None,
        };
        assert_eq!(
            heartbeat.validate().expect_err("reject").code(),
            "unsupported_protocol"
        );
    }

    fn sample() -> HealthSample {
        HealthSample {
            sampled_at: crate::timestamp::now(),
            cpu_percent: 41.5,
            memory_used_bytes: 8 * 1024 * 1024 * 1024,
            memory_total_bytes: 16 * 1024 * 1024 * 1024,
            disk_total_bytes: 512 * 1024 * 1024 * 1024,
            disk_available_bytes: 128 * 1024 * 1024 * 1024,
        }
    }

    #[test]
    fn a_heartbeat_without_a_sample_is_still_valid() {
        let heartbeat = HeartbeatRequest {
            protocol_version: PROTOCOL_VERSION,
            agent_version: "0.1.0".to_owned(),
            uptime_secs: 10,
            device_count: 3,
            outbox_depth: 0,
            health: None,
        };
        assert!(heartbeat.validate().is_ok());
    }

    #[test]
    fn a_health_sample_cannot_exceed_its_physical_domain() {
        let mut bad = sample();
        bad.cpu_percent = 140.0;
        assert_eq!(
            bad.validate().expect_err("reject").code(),
            "field_out_of_range"
        );

        let mut negative = sample();
        negative.cpu_percent = f32::NAN;
        assert!(negative.validate().is_err());

        let mut impossible = sample();
        impossible.memory_used_bytes = impossible.memory_total_bytes + 1;
        assert!(impossible.validate().is_err());

        let mut disk = sample();
        disk.disk_available_bytes = disk.disk_total_bytes + 1;
        assert!(disk.validate().is_err());
    }

    #[test]
    fn health_percentages_are_derived_and_guarded_against_division_by_zero() {
        let base = sample();
        let memory = base.memory_used_percent().expect("memory reported");
        assert!((memory - 50.0).abs() < f32::EPSILON, "{memory}");
        let disk = base.disk_free_percent().expect("disks reported");
        assert!((disk - 25.0).abs() < f32::EPSILON, "{disk}");

        let empty = HealthSample {
            memory_total_bytes: 0,
            disk_total_bytes: 0,
            ..base
        };
        assert!(empty.memory_used_percent().is_none());
        assert!(empty.disk_free_percent().is_none());
    }

    #[test]
    fn an_old_heartbeat_without_the_sample_field_still_parses() {
        // An agent built before the sample existed sends no `health` key. The
        // field is additive, so the server must accept that heartbeat rather
        // than rejecting a machine that simply has not been updated.
        let json = r#"{
            "protocol_version": 1,
            "agent_version": "0.1.0",
            "uptime_secs": 60,
            "device_count": 4,
            "outbox_depth": 0
        }"#;
        assert!(json.is_ascii());
        let heartbeat: HeartbeatRequest = serde_json::from_str(json).expect("parse");
        assert!(heartbeat.health.is_none());
    }

    #[test]
    fn responses_round_trip_through_json() {
        let response = RegisterResponse {
            pc_id: PcId::new(),
            credential: "secret".to_owned(),
            protocol_version: PROTOCOL_VERSION,
            heartbeat_interval_secs: 15,
        };
        let json = serde_json::to_string(&response).expect("serialise");
        assert_eq!(
            serde_json::from_str::<RegisterResponse>(&json).expect("parse"),
            response
        );
    }

    #[test]
    fn error_envelope_has_a_stable_shape() {
        let error = ApiError {
            code: "permission_denied".to_owned(),
            message: "insufficient role".to_owned(),
        };
        let json = serde_json::to_value(&error).expect("serialise");
        assert!(json.get("code").is_some());
        assert!(json.get("message").is_some());
    }
}
