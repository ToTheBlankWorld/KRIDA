//! KRIDA shared foundation.
//!
//! This crate holds the vocabulary every KRIDA component speaks: domain
//! identifiers, the peripheral taxonomy, event and alert contracts, the wire
//! protocol and the authorisation model. It is deliberately free of I/O, async
//! runtimes and platform code, which keeps it deterministic, cheap to test and
//! impossible to drift between the agent and the server.

#![deny(missing_docs)]
#![deny(missing_debug_implementations)]

pub mod alert;
pub mod asset;
pub mod classify;
pub mod device;
pub mod error;
pub mod event;
pub mod ids;
pub mod inventory;
pub mod meta;
pub mod presence;
pub mod protocol;
pub mod rbac;
pub mod session;
pub mod timestamp;
