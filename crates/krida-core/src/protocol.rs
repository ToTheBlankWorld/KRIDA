//! Agent/server wire protocol.
//!
//! Every request carries an explicit protocol version and is validated before any
//! field is trusted. A version mismatch is a hard refusal rather than a best-effort
//! parse: an agent that speaks a newer contract could otherwise write data the
//! server will misinterpret, which is worse than a clear failure.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
}

impl HeartbeatRequest {
    /// Validates the heartbeat.
    ///
    /// # Errors
    ///
    /// Returns [`KridaError::UnsupportedProtocol`] on a version mismatch or
    /// [`KridaError::FieldTooLong`] for an implausible agent version.
    pub fn validate(&self) -> Result<()> {
        check_protocol(self.protocol_version)?;
        validate_text("agent_version", &self.agent_version, MAX_AGENT_VERSION)?;
        Ok(())
    }
}

/// Server acknowledgement of a heartbeat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeartbeatResponse {
    /// Server clock, so the agent can detect drift without trusting its own.
    pub server_time: DateTime<Utc>,
    /// Seconds until the next heartbeat.
    pub next_heartbeat_secs: u32,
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
        };
        assert_eq!(
            heartbeat.validate().expect_err("reject").code(),
            "unsupported_protocol"
        );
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
