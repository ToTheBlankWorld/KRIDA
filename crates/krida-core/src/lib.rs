//! KRIDA shared foundation.
//!
//! This crate holds the vocabulary that every KRIDA component speaks: domain
//! identifiers, the peripheral and event taxonomy, wire protocol contracts and
//! the error catalogue. It is deliberately free of I/O, async runtimes and
//! platform code, which keeps it deterministic and cheap to test and prevents
//! the agent and the server from drifting apart at the contract boundary.
//!
//! # Layering
//!
//! ```text
//! krida-core   ←  krida-agent
//!              ←  krida-server
//!              ←  krida-cli
//! ```
//!
//! Nothing in this crate may depend on a component crate. If a type is needed
//! by both binaries, it belongs here; if it is needed by only one, it does not.

#![deny(missing_docs)]
#![deny(missing_debug_implementations)]

pub mod meta;
