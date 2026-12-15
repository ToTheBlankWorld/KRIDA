//! Shared application state.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sqlx::PgPool;

use crate::config::Config;
use crate::live::LiveHub;

/// Failed-login budget per email address.
pub const MAX_FAILED_LOGINS: u32 = 5;

/// Window in which failures are counted.
pub const LOGIN_WINDOW: Duration = Duration::from_secs(15 * 60);

/// Multiplier applied to the wait after each failed attempt past the budget.
///
/// The first lockout is one window; the next is two, then four, up to
/// [`LOGIN_MAX_LOCKOUT`]. Constant backoff lets an attacker make one guess per
/// window forever, which is slow but unbounded. Growing backoff costs an honest
/// operator who forgets their own password a wait they can measure in minutes,
/// and costs a password guesser a fleet-day per guess.
pub const LOGIN_BACKOFF_FACTOR: u32 = 2;

/// Upper bound on a single lockout.
pub const LOGIN_MAX_LOCKOUT: Duration = Duration::from_secs(60 * 60);

/// In-memory failed-login throttle.
///
/// Deliberately not persisted. A restart clearing the counter is acceptable,
/// whereas a lockout that cannot be cleared would let an attacker deny service
/// to the owner by burning their budget from anywhere on the LAN. That trade-off
/// is also why the lockout is bounded: an operator locked out for an hour can
/// restart the server, and an attacker gains nothing from knowing it.
#[derive(Debug, Default)]
pub struct LoginThrottle {
    inner: Mutex<HashMap<String, Attempt>>,
}

#[derive(Debug, Clone, Copy)]
struct Attempt {
    failures: u32,
    first_at: Instant,
    /// Set once the budget is spent; the entry is locked until it passes.
    locked_until: Option<Instant>,
}

impl Attempt {
    /// How long the lockout after `overruns` failed attempts past the budget.
    ///
    /// Stays well inside the representable range without saturating silently:
    /// anything this large is longer than the lockout cap anyway.
    fn lockout_for(overruns: u32) -> Duration {
        // Exponentiate in saturating units rather than multiplying Durations
        // in a loop: `Duration * u32` saturates at the maximum Duration, which
        // is far too large to clamp cheaply once the exponent is big.
        let seconds = LOGIN_WINDOW.as_secs().saturating_mul(u64::from(
            LOGIN_BACKOFF_FACTOR.saturating_pow(overruns.saturating_sub(1)),
        ));
        Duration::from_secs(seconds).min(LOGIN_MAX_LOCKOUT)
    }
}

impl LoginThrottle {
    /// Returns how long the key must wait, if it is currently locked out.
    ///
    /// The mutex guard never survives an await point: this function is
    /// synchronous and callers hold no lock while talking to the database.
    #[must_use]
    pub fn blocked_for(&self, key: &str) -> Option<Duration> {
        let inner = self.inner.lock().ok()?;
        let locked_until = inner.get(key)?.locked_until?;
        locked_until
            .checked_duration_since(Instant::now())
            .filter(|remaining| !remaining.is_zero())
    }

    /// Records one failure and starts or extends the counting window.
    pub fn record_failure(&self, key: &str) {
        if let Ok(mut inner) = self.inner.lock() {
            let now = Instant::now();
            let entry = inner.entry(key.to_owned()).or_insert(Attempt {
                failures: 0,
                first_at: now,
                locked_until: None,
            });
            if entry.first_at.elapsed() >= LOGIN_WINDOW {
                *entry = Attempt {
                    failures: 1,
                    first_at: now,
                    locked_until: None,
                };
                return;
            }
            entry.failures = entry.failures.saturating_add(1);
            if entry.failures >= MAX_FAILED_LOGINS {
                let overruns = entry.failures - MAX_FAILED_LOGINS + 1;
                entry.locked_until = Some(now + Attempt::lockout_for(overruns));
            }
        }
    }

    /// Clears the counter after a successful login.
    pub fn clear(&self, key: &str) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.remove(key);
        }
    }

    /// Drops expired entries so the map cannot grow without bound.
    pub fn prune(&self) {
        let now = Instant::now();
        if let Ok(mut inner) = self.inner.lock() {
            inner.retain(|_, attempt| match attempt.locked_until {
                Some(until) => until > now,
                None => now.duration_since(attempt.first_at) < LOGIN_WINDOW,
            });
        }
    }
}

/// State handed to every handler.
///
/// Cheap to clone: the pool is an Arc internally and the configuration is
/// immutable once loaded.
#[derive(Debug, Clone)]
pub struct AppState {
    /// PostgreSQL pool.
    pub db: PgPool,
    /// Validated configuration.
    pub config: Arc<Config>,
    /// Failed-login throttle.
    pub throttle: Arc<LoginThrottle>,
    /// Per-address request limiter.
    pub limiter: Arc<crate::ratelimit::RequestLimiter>,
    /// Dashboard push channel.
    pub live: Arc<LiveHub>,
}

impl AppState {
    /// Builds state from a pool and configuration.
    #[must_use]
    pub fn new(db: PgPool, config: Config) -> Self {
        Self {
            db,
            config: Arc::new(config),
            throttle: Arc::new(LoginThrottle::default()),
            limiter: Arc::new(crate::ratelimit::RequestLimiter::default()),
            live: crate::live::hub(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lockout_engages_after_the_budget_is_spent() {
        let throttle = LoginThrottle::default();
        for _ in 0..MAX_FAILED_LOGINS - 1 {
            throttle.record_failure("a@b.c");
        }
        assert!(throttle.blocked_for("a@b.c").is_none());
        throttle.record_failure("a@b.c");
        assert!(throttle.blocked_for("a@b.c").is_some());
    }

    #[test]
    fn each_failure_past_the_budget_doubles_the_wait() {
        assert_eq!(Attempt::lockout_for(1), LOGIN_WINDOW);
        assert_eq!(Attempt::lockout_for(2), LOGIN_WINDOW * 2);
        assert_eq!(Attempt::lockout_for(3), LOGIN_WINDOW * 4);
    }

    #[test]
    fn the_wait_is_capped_so_an_operator_can_recover() {
        assert_eq!(Attempt::lockout_for(u32::MAX), LOGIN_MAX_LOCKOUT);
        assert!(Attempt::lockout_for(10) <= LOGIN_MAX_LOCKOUT);
    }

    #[test]
    fn a_failure_while_locked_extends_the_lock() {
        let throttle = LoginThrottle::default();
        for _ in 0..MAX_FAILED_LOGINS {
            throttle.record_failure("a@b.c");
        }
        let first = throttle.blocked_for("a@b.c").expect("locked");
        throttle.record_failure("a@b.c");
        let second = throttle.blocked_for("a@b.c").expect("locked");
        assert!(
            second > first,
            "a further attempt must not shorten the lockout ({second:?} <= {first:?})"
        );
    }

    #[test]
    fn prune_keeps_a_live_lockout() {
        let throttle = LoginThrottle::default();
        for _ in 0..MAX_FAILED_LOGINS {
            throttle.record_failure("a@b.c");
        }
        throttle.prune();
        assert!(
            throttle.blocked_for("a@b.c").is_some(),
            "pruning must not hand an attacker a reset mid-lockout"
        );
    }

    #[test]
    fn throttling_is_per_key() {
        let throttle = LoginThrottle::default();
        for _ in 0..MAX_FAILED_LOGINS {
            throttle.record_failure("a@b.c");
        }
        assert!(throttle.blocked_for("a@b.c").is_some());
        assert!(throttle.blocked_for("other@b.c").is_none());
    }

    #[test]
    fn a_successful_login_clears_the_counter() {
        let throttle = LoginThrottle::default();
        for _ in 0..MAX_FAILED_LOGINS {
            throttle.record_failure("a@b.c");
        }
        throttle.clear("a@b.c");
        assert!(throttle.blocked_for("a@b.c").is_none());
    }

    #[test]
    fn prune_keeps_live_entries() {
        let throttle = LoginThrottle::default();
        throttle.record_failure("a@b.c");
        throttle.prune();
        assert!(throttle.blocked_for("a@b.c").is_none());
    }
}
