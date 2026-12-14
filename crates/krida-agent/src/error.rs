//! Agent error types.

use thiserror::Error;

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
