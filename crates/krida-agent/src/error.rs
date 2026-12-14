//! Agent error types.

use thiserror::Error;

/// Failure while running the agent outside the device layer.
///
/// The variants separate "the operator configured something wrong" from "the
/// machine failed": the first is actionable in a log line, the second may be
/// transient. Nothing in this type carries a secret, so it is safe to log and
/// safe to return from the service entry point.
#[derive(Debug, Error)]
pub enum AgentError {
    /// The configuration is missing, malformed or outside its accepted range.
    #[error("configuration error: {0}")]
    Config(String),

    /// A file could not be read or written.
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),

    /// The durable outbox refused an operation.
    #[error("outbox error: {0}")]
    Storage(String),

    /// A queued event could not be encoded or decoded.
    #[error("event encoding error: {0}")]
    Encoding(#[from] serde_json::Error),

    /// The logging subsystem could not be started.
    #[error("logging error: {0}")]
    Logging(String),

    /// The Windows service manager refused an operation.
    #[error("service error: {0}")]
    Service(String),

    /// The device platform failed.
    #[error(transparent)]
    Platform(#[from] PlatformError),

    /// The runtime reached a state it cannot continue from.
    #[error("runtime error: {0}")]
    Runtime(String),
}

/// Failure while talking to the platform device tree.
#[derive(Debug, Error)]
pub enum PlatformError {
    /// The Windows SetupAPI call failed.
    #[error("device enumeration failed: {message} (code {code:#010x})")]
    Enumerate {
        /// Human-readable description of the failing call.
        message: String,
        /// Windows error code.
        code: u32,
    },

    /// A notification subscription could not be established.
    #[error("device notification registration failed: {message} (code {code:#010x})")]
    Subscribe {
        /// Human-readable description of the failing call.
        message: String,
        /// Windows error code.
        code: u32,
    },

    /// The platform source is unavailable on this build.
    #[error("the Windows device source is not available on this platform")]
    Unavailable,

    /// A value from the platform could not be interpreted.
    #[error("unexpected platform data: {0}")]
    Invalid(String),
}
