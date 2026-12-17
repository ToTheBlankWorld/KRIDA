//! KRIDA central server.
//!
//! The server is the only component that decides anything. Agents report
//! observations; operators state intentions; every rule that turns one into the
//! other lives here, behind authentication and an audited write path.

pub mod alerts;
pub mod assets;
pub mod auth;
pub mod config;
pub mod db;
pub mod engine;
pub mod error;
pub mod extract;
pub mod inventory_csv;
pub mod live;
pub mod paging;
pub mod pki;
pub mod ratelimit;
pub mod routes;
pub mod sessions;
pub mod state;
pub mod store;

pub use config::Config;
pub use state::AppState;

/// Builds the application router.
pub fn build_router(state: AppState) -> axum::Router {
    routes::router(state)
}
