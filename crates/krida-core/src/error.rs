//! Error catalogue.
//!
//! Every error carries a stable machine-readable code. The code is part of the
//! public API: clients switch on it, dashboards translate it, and support
//! references it. Messages may change; codes may not, except by a protocol
//! version bump.

use thiserror::Error;

/// Result alias used across KRIDA.
pub type Result<T> = std::result::Result<T, KridaError>;

/// Every error KRIDA can produce.
#[derive(Debug, Error)]
pub enum KridaError {
    /// A required field was empty or whitespace.
    #[error("field `{field}` must not be empty")]
    EmptyField {
        /// Name of the offending field.
        field: &'static str,
    },

    /// A field exceeded its documented maximum length.
    #[error("field `{field}` exceeds {max} characters")]
    FieldTooLong {
        /// Name of the offending field.
        field: &'static str,
        /// Maximum permitted length.
        max: usize,
    },

    /// A value fell outside its permitted range.
    #[error("field `{field}` is out of range")]
    OutOfRange {
        /// Name of the offending field.
        field: &'static str,
    },

    /// The peer speaks a protocol version this build does not accept.
    #[error("unsupported protocol version {got}; this build supports {min}..={max}")]
    UnsupportedProtocol {
        /// Version presented by the peer.
        got: u16,
        /// Lowest accepted version.
        min: u16,
        /// Highest accepted version.
        max: u16,
    },

    /// Judgement that the supplied evidence is insufficient to attribute a device.
    #[error("insufficient device evidence: {reason}")]
    InsufficientEvidence {
        /// Why the evidence was rejected.
        reason: String,
    },

    /// A batch was larger than the server accepts.
    #[error("batch of {size} exceeds the limit of {max}")]
    BatchTooLarge {
        /// Size supplied.
        size: usize,
        /// Maximum accepted size.
        max: usize,
    },

    /// The caller is not permitted to perform the action.
    #[error("permission denied: {permission}")]
    PermissionDenied {
        /// Name of the permission that was missing.
        permission: &'static str,
    },

    /// A JSON payload did not match the expected shape.
    #[error("malformed payload: {0}")]
    MalformedPayload(String),
}

impl KridaError {
    /// Returns the stable machine-readable code for this error.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::EmptyField { .. } => "field_empty",
            Self::FieldTooLong { .. } => "field_too_long",
            Self::OutOfRange { .. } => "field_out_of_range",
            Self::UnsupportedProtocol { .. } => "unsupported_protocol",
            Self::InsufficientEvidence { .. } => "insufficient_evidence",
            Self::BatchTooLarge { .. } => "batch_too_large",
            Self::PermissionDenied { .. } => "permission_denied",
            Self::MalformedPayload(_) => "malformed_payload",
        }
    }
}

/// Trims and validates a required free-text field.
///
/// # Errors
///
/// Returns [`KridaError::EmptyField`] when the trimmed value is empty and
/// [`KridaError::FieldTooLong`] when it exceeds `max` characters.
pub fn validate_text(field: &'static str, value: &str, max: usize) -> Result<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(KridaError::EmptyField { field });
    }
    if trimmed.chars().count() > max {
        return Err(KridaError::FieldTooLong { field, max });
    }
    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_stable_and_lowercase() {
        let errors = [
            KridaError::EmptyField { field: "x" },
            KridaError::FieldTooLong { field: "x", max: 1 },
            KridaError::OutOfRange { field: "x" },
            KridaError::UnsupportedProtocol {
                got: 2,
                min: 1,
                max: 1,
            },
            KridaError::InsufficientEvidence {
                reason: String::new(),
            },
            KridaError::BatchTooLarge { size: 2, max: 1 },
            KridaError::PermissionDenied { permission: "p" },
            KridaError::MalformedPayload(String::new()),
        ];
        for error in &errors {
            let code = error.code();
            assert!(!code.is_empty());
            assert!(code.chars().all(|c| c.is_ascii_lowercase() || c == '_'));
        }
    }

    #[test]
    fn blank_text_is_rejected() {
        assert!(validate_text("name", "   ", 10).is_err());
        assert!(validate_text("name", "", 10).is_err());
    }

    #[test]
    fn text_is_trimmed_and_bounded_by_characters() {
        assert_eq!(validate_text("name", "  pc-01  ", 10).expect("ok"), "pc-01");
        // Multibyte characters count once, not once per byte.
        assert!(validate_text("name", "игровой", 10).is_ok());
        assert!(validate_text("name", "abcdefghijk", 10).is_err());
    }
}
