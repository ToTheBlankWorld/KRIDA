//! KRIDA Windows agent.
//!
//! The agent is the half of the platform that touches hardware. It watches the
//! Windows device tree, resolves which physical peripheral each device is,
//! and reports arrivals and removals to the server.
//!
//! Everything that is not Windows lives in modules that compile and test on
//! any host:
//!
//! - [`platform`] defines [`platform::DeviceSource`], the trait through which
//!   the agent learns what is plugged in. The Windows implementation is one
//!   implementation; [`platform::mock`] is another, so the whole pipeline can
//!   be exercised without hardware. A test that drives the mock proves the
//!   pipeline, never the driver-facing behaviour — only a run on Windows
//!   proves that.
//! - [`inventory`] turns source output into the normalised device list the rest
//!   of the agent consumes: classification, identity resolution and parent-child
//!   association happen here, once, so no other module re-derives them.
//! - [`monitor`] drives those two from an event loop and returns the arrival
//!   and removal decisions the transport layer turns into protocol events. It
//!   contains no Win32 and no I/O beyond the [`platform::DeviceSource`] it was
//!   given, so the whole pipeline runs in a test.
//!
//! Platform-specific code is confined to [`platform::windows`] and is denied
//! `unsafe` everywhere else by the workspace lint configuration.

#![deny(missing_docs)]
#![deny(missing_debug_implementations)]

pub mod config;
pub mod credential;
pub mod error;
pub mod health;
pub mod inventory;
pub mod latency;
pub mod link;
pub mod logging;
pub mod monitor;
pub mod outbox;
pub mod platform;
pub mod service;
pub mod simulator;
pub mod transport;
