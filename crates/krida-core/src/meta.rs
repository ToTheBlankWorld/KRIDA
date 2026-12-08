//! Compile-time product metadata.
//!
//! These constants are the single source of truth for the product name and the
//! wire protocol version. The protocol version is duplicated nowhere else: the
//! agent and the server both read it from here, so a mismatch cannot arise from
//! one component updating its own copy.

/// Product name, used in logs, user agents and diagnostics.
pub const PRODUCT_NAME: &str = "KRIDA";

/// Crate version, taken from `Cargo.toml` at compile time.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Current wire protocol version.
///
/// This is bumped only for breaking changes to the agent/server contract. An
/// agent whose protocol version is not accepted by the server refuses to
/// operate rather than sending data the server will misinterpret.
pub const PROTOCOL_VERSION: u16 = 1;

/// Lowest protocol version this build can interoperate with.
pub const MIN_PROTOCOL_VERSION: u16 = 1;

/// Highest protocol version this build can interoperate with.
pub const MAX_PROTOCOL_VERSION: u16 = 1;

// The supported window must contain the current protocol version. Enforced at
// compile time so that a mismatched constant cannot ship.
const _: () = assert!(MIN_PROTOCOL_VERSION <= PROTOCOL_VERSION);
const _: () = assert!(PROTOCOL_VERSION <= MAX_PROTOCOL_VERSION);

/// Returns `true` when `version` falls inside this build's supported window.
///
/// # Examples
///
/// ```
/// use krida_core::meta::{is_supported_protocol, PROTOCOL_VERSION};
///
/// assert!(is_supported_protocol(PROTOCOL_VERSION));
/// assert!(!is_supported_protocol(0));
/// ```
#[must_use]
pub const fn is_supported_protocol(version: u16) -> bool {
    version >= MIN_PROTOCOL_VERSION && version <= MAX_PROTOCOL_VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_name_is_stable() {
        assert_eq!(PRODUCT_NAME, "KRIDA");
    }

    #[test]
    fn version_is_a_semver_triple() {
        let parts: Vec<&str> = VERSION.split('.').collect();
        assert_eq!(
            parts.len(),
            3,
            "VERSION must be MAJOR.MINOR.PATCH, got {VERSION}"
        );
        for part in parts {
            assert!(
                part.chars().all(|c| c.is_ascii_digit()),
                "VERSION component must be numeric, got {part}"
            );
        }
    }

    #[test]
    fn supported_window_is_inclusive() {
        assert!(is_supported_protocol(MIN_PROTOCOL_VERSION));
        assert!(is_supported_protocol(MAX_PROTOCOL_VERSION));
    }

    #[test]
    fn unsupported_versions_are_rejected() {
        assert!(!is_supported_protocol(0));
        assert!(!is_supported_protocol(MAX_PROTOCOL_VERSION + 1));
        assert!(!is_supported_protocol(u16::MAX));
    }
}
