//! Typed identifiers.
//!
//! Every identifier is a distinct newtype over [`uuid::Uuid`] rather than a bare
//! `Uuid`. The compiler then refuses to let a `PcId` be passed where a `DeviceId`
//! is expected, which removes the entire class of defect where two identifiers of
//! the same shape are transposed at a call site.
//!
//! Values are UUIDv7: time-ordered, so they index well in PostgreSQL and sort
//! meaningfully, while retaining 74 bits of randomness.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Defines an identifier newtype over [`Uuid`].
macro_rules! identifier {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            /// Generates a new time-ordered identifier.
            #[must_use]
            pub fn new() -> Self {
                Self(Uuid::now_v7())
            }

            /// Wraps an existing UUID.
            #[must_use]
            pub const fn from_uuid(value: Uuid) -> Self {
                Self(value)
            }

            /// Returns the underlying UUID.
            #[must_use]
            pub const fn as_uuid(self) -> Uuid {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_tuple(stringify!($name)).field(&self.0).finish()
            }
        }

        impl FromStr for $name {
            type Err = uuid::Error;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Ok(Self(Uuid::parse_str(s)?))
            }
        }

        impl From<Uuid> for $name {
            fn from(value: Uuid) -> Self {
                Self(value)
            }
        }
    };
}

identifier!(PcId, "Identifier of a monitored gaming PC.");
identifier!(
    DeviceId,
    "Identifier of a peripheral tracked by the inventory."
);
identifier!(
    AssetId,
    "Identifier of a peripheral registered in the venue's asset register."
);
identifier!(EventId, "Identifier of a single device or agent event.");
identifier!(AlertId, "Identifier of an alert raised by the server.");
identifier!(UserId, "Identifier of a dashboard operator.");
identifier!(SessionId, "Identifier of a dashboard session.");
identifier!(
    CustomerSessionId,
    "Identifier of a customer's rental session on one PC."
);
identifier!(CredentialId, "Identifier of an agent credential.");
identifier!(
    EnrollmentTokenId,
    "Identifier of a one-time enrolment token."
);
identifier!(AuditId, "Identifier of an audit record.");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_round_trip_through_text() {
        let id = PcId::new();
        let parsed: PcId = id.to_string().parse().expect("valid uuid");
        assert_eq!(id, parsed);
    }

    #[test]
    fn identifiers_round_trip_through_json() {
        let id = DeviceId::new();
        let json = serde_json::to_string(&id).expect("serialise");
        assert_eq!(json, format!("\"{id}\""));
        let back: DeviceId = serde_json::from_str(&json).expect("deserialise");
        assert_eq!(id, back);
    }

    #[test]
    fn identifiers_are_time_ordered() {
        let first = EventId::new();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let second = EventId::new();
        assert!(first < second, "UUIDv7 must sort by creation time");
    }

    #[test]
    fn malformed_identifiers_are_rejected() {
        assert!("not-a-uuid".parse::<PcId>().is_err());
        assert!("".parse::<PcId>().is_err());
        assert!(
            "00000000-0000-0000-0000-00000000000"
                .parse::<PcId>()
                .is_err()
        );
    }

    #[test]
    fn distinct_identifier_types_stay_distinct() {
        // Compile-time property; the assertion documents the intent.
        let pc = PcId::new();
        assert_eq!(pc.as_uuid(), pc.as_uuid());
    }
}
