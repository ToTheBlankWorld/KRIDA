//! A per-source-address request limiter.
//!
//! The per-email login throttle in [`crate::state`] defends one account against
//! password guessing. It does not defend the *process*: a caller can rotate
//! addresses, or simply spend the server's CPU on the login path by making the
//! hash cost the only thing between it and an unbounded request rate. An
//! authenticated operator can also issue list and export reads as fast as the
//! database answers them. Both are denial-of-service shapes, and until this
//! module existed the product had no answer to either.
//!
//! The design is deliberately boring:
//!
//! * **Per address, not per account.** The limiter runs before authentication,
//!   so it cannot know an identity. It is a flood bound — a fairness and
//!   availability control — while the login throttle remains the per-account
//!   control. Neither replaces the other.
//! * **Three classes, three budgets.** A WebSocket handshake and a login are not
//!   the same traffic as a heartbeat or an export. Classification is by path,
//!   and an unclassified path is not limited at all (static assets, the
//!   liveness probe), because a badly sized dashboard chunk must never make the
//!   product look down.
//! * **Token bucket, not a fixed window.** A fixed window lets a caller burst
//!   twice the budget across the boundary. A bucket refills continuously and
//!   caps at the budget, so a steady client is never punished for arriving one
//!   millisecond after a window reset.
//! * **Bounded memory.** The map is capped and evicts the least recently used
//!   entry. An address-rotating flood therefore costs the attacker the very
//!   entries it needs to keep, rather than growing the server's heap.
//!
//! In-process only. A second server process has its own buckets, and that is
//! stated rather than hidden: the deployment this product targets is one server
//! per venue.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderValue, Request, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::json;
use tracing::warn;

use crate::state::AppState;

/// Refill window every budget is expressed over.
pub const WINDOW: Duration = Duration::from_secs(60);

/// Login attempts accepted from one address per window.
///
/// Small on purpose: an operator signs in a handful of times a day, while a
/// password guesser wants thousands of attempts a minute. Ten leaves room for a
/// mistyped password and a shift change, and the per-email throttle still
/// decides how many failures a single account absorbs.
pub const LOGIN_REQUESTS: u32 = 10;

/// Agent requests accepted from one address per window.
///
/// A heartbeat every fifteen seconds is four a minute; an event batch arrives
/// with the heartbeat or when a device changes. A machine flapping its
/// connection can retry for a while without hitting this.
pub const AGENT_REQUESTS: u32 = 300;

/// Everything else under the API, per address and window.
///
/// The dashboard reads a page at a time and holds a live socket for changes, so
/// ten requests a second is far more than an operator generates. It is a
/// ceiling for a misbehaving client, not a quota for a busy one.
pub const API_REQUESTS: u32 = 600;

/// Addresses tracked before the oldest entry is evicted.
pub const MAX_TRACKED: usize = 4096;

/// Which budget a request is counted against.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RateClass {
    /// `/api/v1/auth/login` and `/api/v1/auth/password`.
    ///
    /// Password change shares the login budget because it verifies the current
    /// password with Argon2 on every call: a flood against it costs the server
    /// the same CPU as a login flood.
    Login,
    /// `/api/v1/agent/*`.
    Agent,
    /// Every other API path.
    Api,
}

/// Per-class budgets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Login attempts per window.
    pub login: u32,
    /// Agent requests per window.
    pub agent: u32,
    /// Authenticated-API requests per window.
    pub api: u32,
}

impl Limits {
    /// Budget for one class.
    #[must_use]
    pub const fn for_class(self, class: RateClass) -> u32 {
        match class {
            RateClass::Login => self.login,
            RateClass::Agent => self.agent,
            RateClass::Api => self.api,
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            login: LOGIN_REQUESTS,
            agent: AGENT_REQUESTS,
            api: API_REQUESTS,
        }
    }
}

/// The answer for one request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// The request may proceed and has spent one token.
    Allowed,
    /// The budget is spent; the caller should wait this long.
    Denied {
        /// How long until one token is available, rounded up to a second.
        retry_after: Duration,
    },
}

impl Decision {
    /// Whether the request may proceed.
    #[must_use]
    pub const fn is_allowed(self) -> bool {
        matches!(self, Self::Allowed)
    }
}

#[derive(Clone, Copy, Debug)]
struct Bucket {
    tokens: f64,
    updated: Instant,
}

/// In-memory token buckets keyed by `(class, address)`.
#[derive(Debug)]
pub struct RequestLimiter {
    limits: Limits,
    max_tracked: usize,
    buckets: Mutex<HashMap<(RateClass, IpAddr), Bucket>>,
}

impl Default for RequestLimiter {
    fn default() -> Self {
        Self::new(Limits::default())
    }
}

impl RequestLimiter {
    /// Builds a limiter with explicit budgets.
    #[must_use]
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            max_tracked: MAX_TRACKED,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Builds a limiter that tracks at most `max_tracked` addresses.
    ///
    /// Exposed so the eviction path can be exercised without filling a map with
    /// four thousand addresses.
    #[must_use]
    pub fn with_capacity(limits: Limits, max_tracked: usize) -> Self {
        Self {
            limits,
            max_tracked: max_tracked.max(1),
            buckets: Mutex::new(HashMap::new()),
        }
    }

    /// Counts one request from `address` and decides.
    #[must_use]
    pub fn check(&self, class: RateClass, address: IpAddr) -> Decision {
        self.check_at(class, address, Instant::now())
    }

    /// Counts one request at an explicit instant.
    ///
    /// The clock is a parameter so refill behaviour is tested deterministically
    /// rather than by sleeping.
    #[must_use]
    pub fn check_at(&self, class: RateClass, address: IpAddr, now: Instant) -> Decision {
        let capacity = f64::from(self.limits.for_class(class).max(1));
        let refill_per_second = capacity / WINDOW.as_secs_f64();
        let key = (class, address);

        let Ok(mut buckets) = self.buckets.lock() else {
            // A poisoned lock means another thread panicked while holding it.
            // Refusing service to everyone would turn one panic into an outage,
            // so the limiter fails open and the request path stays up.
            return Decision::Allowed;
        };

        if !buckets.contains_key(&key) && buckets.len() >= self.max_tracked {
            make_room(&mut buckets, self.max_tracked, now);
        }

        let bucket = buckets.entry(key).or_insert(Bucket {
            tokens: capacity,
            updated: now,
        });

        // A monotonic clock cannot go backwards, but `saturating_duration_since`
        // says so at the type level and keeps a caller-supplied instant in tests
        // from producing a negative refill.
        let elapsed = now.saturating_duration_since(bucket.updated).as_secs_f64();
        bucket.tokens = (bucket.tokens + elapsed * refill_per_second).min(capacity);
        bucket.updated = now;

        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            return Decision::Allowed;
        }

        let deficit = (1.0 - bucket.tokens).max(f64::MIN_POSITIVE);
        let seconds = (deficit / refill_per_second).ceil();
        let retry_after = Duration::try_from_secs_f64(seconds)
            .unwrap_or(WINDOW)
            .max(Duration::from_secs(1));
        Decision::Denied { retry_after }
    }

    /// Drops buckets that have fully refilled, so an idle address is forgotten.
    pub fn prune(&self) {
        self.prune_idle_at(Instant::now());
    }

    /// Drops fully refilled buckets at an explicit instant.
    ///
    /// A bucket with a full budget carries no information: forgetting it and
    /// creating a fresh one produce exactly the same next decision.
    pub fn prune_idle_at(&self, now: Instant) {
        if let Ok(mut buckets) = self.buckets.lock() {
            buckets.retain(|(class, _), bucket| {
                let capacity = f64::from(self.limits.for_class(*class).max(1));
                let elapsed = now.saturating_duration_since(bucket.updated).as_secs_f64();
                bucket.tokens + elapsed * (capacity / WINDOW.as_secs_f64()) < capacity
            });
        }
    }

    /// Number of tracked addresses, for tests and diagnostics.
    #[must_use]
    pub fn tracked(&self) -> usize {
        self.buckets.lock().map(|map| map.len()).unwrap_or(0)
    }
}

/// Frees at least one slot for a new address.
fn make_room(buckets: &mut HashMap<(RateClass, IpAddr), Bucket>, max_tracked: usize, now: Instant) {
    // First, forget anything that has been idle long enough to be full again.
    buckets.retain(|_, bucket| now.saturating_duration_since(bucket.updated) < WINDOW);

    while buckets.len() >= max_tracked {
        let Some(oldest) = buckets
            .iter()
            .min_by_key(|(_, bucket)| bucket.updated)
            .map(|(key, _)| *key)
        else {
            break;
        };
        buckets.remove(&oldest);
    }
}

/// Maps a request path to a budget, or `None` for an unlimited path.
#[must_use]
pub fn classify(path: &str) -> Option<RateClass> {
    let api = path.strip_prefix("/api/v1")?;
    if api == "/auth/login" || api == "/auth/password" {
        return Some(RateClass::Login);
    }
    if api.starts_with("/agent/") {
        return Some(RateClass::Agent);
    }
    Some(RateClass::Api)
}

/// The address a request came from.
///
/// The connection's own address, never a header: `X-Forwarded-For` is caller
/// controlled and trusting it would let one caller spend every budget at once.
/// The same rule the audit trail follows.
#[must_use]
fn peer_address<B>(request: &Request<B>) -> IpAddr {
    request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map_or(IpAddr::V4(Ipv4Addr::LOCALHOST), |info| info.0.ip())
}

/// Middleware that answers `429` when a budget is spent.
pub async fn guard(State(state): State<AppState>, request: Request<Body>, next: Next) -> Response {
    let Some(class) = classify(request.uri().path()) else {
        return next.run(request).await;
    };

    let address = peer_address(&request);
    match state.limiter.check(class, address) {
        Decision::Allowed => next.run(request).await,
        Decision::Denied { retry_after } => {
            warn!(%address, ?class, "request rate limited");
            let mut response = (
                StatusCode::TOO_MANY_REQUESTS,
                axum::Json(json!({
                    "code": "rate_limited",
                    "message": "Too many requests. Try again shortly.",
                })),
            )
                .into_response();
            response.headers_mut().insert(
                header::RETRY_AFTER,
                HeaderValue::from(retry_after.as_secs()),
            );
            response
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: IpAddr = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1));
    const B: IpAddr = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2));

    fn limiter(per_window: u32) -> RequestLimiter {
        RequestLimiter::new(Limits {
            login: per_window,
            agent: per_window,
            api: per_window,
        })
    }

    #[test]
    fn a_budget_is_spent_then_refused() {
        let limiter = limiter(3);
        let now = Instant::now();
        for _ in 0..3 {
            assert_eq!(limiter.check_at(RateClass::Api, A, now), Decision::Allowed);
        }
        assert!(matches!(
            limiter.check_at(RateClass::Api, A, now),
            Decision::Denied { .. }
        ));
    }

    #[test]
    fn budgets_are_per_address() {
        let limiter = limiter(1);
        let now = Instant::now();
        assert!(limiter.check_at(RateClass::Api, A, now).is_allowed());
        assert!(!limiter.check_at(RateClass::Api, A, now).is_allowed());
        assert!(
            limiter.check_at(RateClass::Api, B, now).is_allowed(),
            "one address must not spend another's budget"
        );
    }

    #[test]
    fn classes_do_not_share_a_budget() {
        let limiter = limiter(1);
        let now = Instant::now();
        assert!(limiter.check_at(RateClass::Login, A, now).is_allowed());
        assert!(
            limiter.check_at(RateClass::Api, A, now).is_allowed(),
            "a spent login budget must not throttle the rest of the API"
        );
        assert!(limiter.check_at(RateClass::Agent, A, now).is_allowed());
    }

    #[test]
    fn a_denied_request_reports_when_it_may_retry() {
        let limiter = limiter(2);
        let now = Instant::now();
        let _ = limiter.check_at(RateClass::Api, A, now);
        let _ = limiter.check_at(RateClass::Api, A, now);
        let Decision::Denied { retry_after } = limiter.check_at(RateClass::Api, A, now) else {
            panic!("the budget must be spent");
        };
        assert!(
            retry_after >= Duration::from_secs(1),
            "a retry delay of zero invites an immediate retry loop: {retry_after:?}"
        );
        assert!(
            retry_after <= WINDOW,
            "the delay must not exceed the window: {retry_after:?}"
        );
    }

    #[test]
    fn a_bucket_refills_continuously() {
        let limiter = limiter(60); // one token per second
        let start = Instant::now();
        for _ in 0..60 {
            assert!(limiter.check_at(RateClass::Api, A, start).is_allowed());
        }
        assert!(!limiter.check_at(RateClass::Api, A, start).is_allowed());
        assert!(
            limiter
                .check_at(RateClass::Api, A, start + Duration::from_secs(1))
                .is_allowed(),
            "one second at one token per second must buy one request"
        );
        assert!(
            !limiter
                .check_at(RateClass::Api, A, start + Duration::from_secs(1))
                .is_allowed()
        );
    }

    #[test]
    fn a_full_bucket_never_grows_past_its_budget() {
        let limiter = limiter(2);
        let start = Instant::now();
        let later = start + WINDOW * 10;
        // Idle for ten windows, then spend; the stored token count is capped.
        assert!(limiter.check_at(RateClass::Api, A, later).is_allowed());
        assert!(limiter.check_at(RateClass::Api, A, later).is_allowed());
        assert!(!limiter.check_at(RateClass::Api, A, later).is_allowed());
    }

    #[test]
    fn the_map_evicts_instead_of_growing() {
        let limiter = RequestLimiter::with_capacity(
            Limits {
                login: 1,
                agent: 1,
                api: 1,
            },
            2,
        );
        let now = Instant::now();
        for index in 1..=8u8 {
            let address = IpAddr::V4(Ipv4Addr::new(10, 0, 0, index));
            let _ = limiter.check_at(
                RateClass::Api,
                address,
                now + Duration::from_millis(u64::from(index)),
            );
        }
        assert!(
            limiter.tracked() <= 2,
            "the limiter grew to {} entries",
            limiter.tracked()
        );
    }

    #[test]
    fn prune_forgets_an_idle_address() {
        let limiter = limiter(10);
        let start = Instant::now();
        let _ = limiter.check_at(RateClass::Api, A, start);
        let _ = limiter.check_at(RateClass::Api, B, start);
        // Both buckets are full again after one window, so both are prunable.
        limiter.prune_idle_at(start + WINDOW);
        assert_eq!(limiter.tracked(), 0);
    }

    #[test]
    fn paths_are_classified_by_what_they_cost() {
        assert_eq!(classify("/api/v1/auth/login"), Some(RateClass::Login));
        assert_eq!(classify("/api/v1/auth/password"), Some(RateClass::Login));
        assert_eq!(classify("/api/v1/agent/heartbeat"), Some(RateClass::Agent));
        assert_eq!(classify("/api/v1/agent/events"), Some(RateClass::Agent));
        assert_eq!(classify("/api/v1/pcs"), Some(RateClass::Api));
        assert_eq!(classify("/api/v1/ws"), Some(RateClass::Api));
        assert_eq!(classify("/healthz"), None);
        assert_eq!(classify("/assets/index-abc.js"), None);
        assert_eq!(classify("/"), None);
        // A path that merely starts with the prefix is still classified: the
        // limiter must not be bypassable by appending a slash.
        assert_eq!(classify("/api/v1/"), Some(RateClass::Api));
    }

    /// Measures one decision, for the performance note in `TESTING_STRATEGY.md`.
    ///
    /// Ignored by default. A timing assertion in the suite would fail on a
    /// loaded build machine for a reason that has nothing to do with the code,
    /// so the number is recorded in the documentation together with the command
    /// that produced it.
    ///
    /// Printing is the point of this test: the number is the result. Production
    /// code keeps stdout closed by lint; this measurement is how the figure in
    /// the docs was obtained, so it is exempt here rather than asserted.
    #[test]
    #[ignore = "measurement, run explicitly with --ignored --nocapture"]
    #[allow(clippy::print_stdout)]
    fn limiter_decision_cost() {
        const CALLS: u32 = 500_000;
        let limiter = RequestLimiter::default();
        let start = Instant::now();
        for index in 0..CALLS {
            let address = IpAddr::V4(Ipv4Addr::new(10, 0, (index % 16) as u8, (index % 64) as u8));
            let _ = limiter.check(RateClass::Api, address);
        }
        let per_call = start.elapsed().as_nanos() / u128::from(CALLS);
        println!("limiter decision: {per_call} ns/op over {CALLS} calls");
    }
}
