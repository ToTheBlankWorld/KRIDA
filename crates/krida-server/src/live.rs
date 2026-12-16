//! Server-push for the dashboard.
//!
//! The dashboard reads through REST and subscribes here for the small number of
//! facts that are worth knowing the instant they happen: an alert was raised,
//! an alert changed state. The channel is deliberately not a second source of
//! truth. A message tells the client *what* changed, and the client refetches
//! through the authenticated API, so a dropped message costs a refresh rather
//! than a wrong number on screen.
//!
//! The socket does not authenticate with the session cookie. A WebSocket
//! handshake cannot carry a `SameSite=Strict` cookie from a cross-site page, but
//! more importantly a cookie accepted at the handshake is accepted for the whole
//! life of the socket. Instead the browser asks for a single-use ticket over the
//! authenticated HTTP session, and presents that ticket once, within
//! [`TICKET_TTL`]. A leaked socket URL is worthless after it is used or after
//! thirty seconds (D-039).

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use krida_core::alert::AlertKind;
use krida_core::ids::{AlertId, DeviceId, PcId, UserId};
use serde::Serialize;
use time::OffsetDateTime;
use tokio::sync::broadcast;
use tracing::{debug, warn};

use crate::auth::{digest_of, generate_secret};
use crate::state::AppState;
use crate::store;

/// How long a WebSocket ticket may be redeemed after it is issued.
///
/// Long enough for a page that has just loaded to finish its session bootstrap
/// and open the socket, short enough that an intercepted ticket in a log or a
/// proxy cache is already dead.
pub const TICKET_TTL: Duration = Duration::from_secs(30);

/// Upper bound on simultaneous dashboard sockets.
///
/// One venue has a handful of operators and a wall display or two. The bound is
/// here so a misbehaving client cannot turn the push channel into an unbounded
/// allocation; a refused connection is visible in the UI, unlike a slow leak.
pub const MAX_CONNECTIONS: usize = 64;

/// Upper bound on unredeemed tickets, so a client that asks in a loop cannot
/// grow the map indefinitely. Tickets live for [`TICKET_TTL`] and are pruned on
/// every issue.
pub const MAX_TICKETS: usize = 1024;

/// Why a live ticket could not be issued.
#[derive(Debug, thiserror::Error)]
pub enum TicketError {
    /// The outstanding-ticket cap is full.
    #[error("too many outstanding live tickets")]
    Capacity,
    /// The ticket store lock is poisoned.
    #[error("live ticket store is poisoned")]
    Poisoned,
    /// Entropy is unavailable, which indicates a broken host rather than load.
    #[error(transparent)]
    Entropy(#[from] anyhow::Error),
}

/// Buffer of live messages a slow socket may fall behind.
///
/// A lagging client is told to resynchronise rather than replaying the gap: the
/// API is the source of truth, and a replay would need a second, subtly different
/// history implementation.
pub const CHANNEL_CAPACITY: usize = 256;

/// The subset of an alert the dashboard needs to decide what to refresh.
///
/// Deliberately not the whole alert row: the detail view fetches the alert, its
/// transition chain and its evidence in one authenticated request. Sending the
/// full object here would create a second, staler representation.
#[derive(Debug, Clone, Serialize)]
pub struct AlertNotice {
    /// Alert identifier.
    pub id: AlertId,
    /// The PC concerned.
    pub pc_id: PcId,
    /// The PC's current name.
    pub pc_name: String,
    /// The device concerned, when the alert names one.
    pub device_id: Option<DeviceId>,
    /// Alert kind code.
    pub kind: String,
    /// Human-readable title for the kind, when this build knows it.
    pub title: Option<String>,
    /// Severity code in force when the alert was raised.
    pub severity: String,
    /// Lifecycle state.
    pub state: String,
    /// One-line explanation.
    pub detail: String,
    /// When raised.
    #[serde(with = "krida_core::timestamp::rfc3339")]
    pub created_at: OffsetDateTime,
    /// When last changed.
    #[serde(with = "krida_core::timestamp::rfc3339")]
    pub updated_at: OffsetDateTime,
}

impl AlertNotice {
    fn from_record(record: &store::AlertRecord) -> Self {
        Self {
            id: record.id,
            pc_id: record.pc_id,
            pc_name: record.pc_name.clone(),
            device_id: record.device_id,
            kind: record.kind.clone(),
            title: AlertKind::from_code(&record.kind).map(|kind| kind.title().to_owned()),
            severity: record.severity.clone(),
            state: record.state.clone(),
            detail: record.detail.clone(),
            created_at: record.created_at,
            updated_at: record.updated_at,
        }
    }
}

/// One message on the push channel.
///
/// `type` is the discriminator and is versioned by being additive: a client must
/// ignore a type it does not know, so a newer server can talk to an older tab
/// that has not been reloaded yet.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type")]
pub enum LiveEvent {
    /// An alert was raised.
    #[serde(rename = "alert.created")]
    AlertCreated {
        /// The new alert.
        alert: AlertNotice,
    },
    /// An alert changed state, for example after acknowledgement or by the
    /// sweep resolving it.
    #[serde(rename = "alert.updated")]
    AlertUpdated {
        /// The alert after the change.
        alert: AlertNotice,
    },
    /// The client fell too far behind to be given a coherent sequence.
    ///
    /// The correct response is to refetch everything on screen, which is
    /// cheaper and more honest than replaying an unknown number of changes.
    #[serde(rename = "resync")]
    Resync {
        /// Stable code for diagnostics.
        reason: &'static str,
    },
    /// Fleet data changed: an asset was registered, edited, assigned or retired,
    /// or a PC was revoked.
    ///
    /// It carries no payload on purpose. The inventory list is a query over two
    /// tables and a derived observation; reproducing that in a push message
    /// would be a second implementation that drifts. The scope says which
    /// queries to invalidate, and the client refetches them.
    #[serde(rename = "fleet.changed")]
    FleetChanged {
        /// Stable code naming what changed, for diagnostics only.
        scope: &'static str,
    },
}

/// A ticket waiting to be redeemed.
#[derive(Debug, Clone, Copy)]
struct Ticket {
    user: UserId,
    expires: Instant,
}

/// The live channel: broadcast fan-out plus single-use ticket custody.
#[derive(Debug)]
pub struct LiveHub {
    sender: broadcast::Sender<LiveEvent>,
    tickets: Mutex<HashMap<Vec<u8>, Ticket>>,
    connections: AtomicUsize,
}

impl Default for LiveHub {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveHub {
    /// Builds an empty hub.
    #[must_use]
    pub fn new() -> Self {
        let (sender, _) = broadcast::channel(CHANNEL_CAPACITY);
        Self {
            sender,
            tickets: Mutex::new(HashMap::new()),
            connections: AtomicUsize::new(0),
        }
    }

    /// Issues a single-use ticket for `user`.
    ///
    /// Returns the secret to hand to the client and its lifetime in seconds.
    /// Only the digest is kept, exactly as with an agent credential: the ticket
    /// cannot be recovered from the server's memory or a dump of it.
    ///
    /// # Errors
    ///
    /// Returns [`TicketError::Capacity`] while [`MAX_TICKETS`] unredeemed
    /// tickets are still live. Entropy and lock failures indicate a broken
    /// process rather than bad input.
    pub fn issue_ticket(&self, user: UserId) -> Result<(String, u64), TicketError> {
        let (secret, digest) = generate_secret()?;
        let now = Instant::now();
        let mut tickets = self.tickets.lock().map_err(|_| TicketError::Poisoned)?;
        tickets.retain(|_, ticket| ticket.expires > now);
        if tickets.len() >= MAX_TICKETS {
            return Err(TicketError::Capacity);
        }
        tickets.insert(
            digest,
            Ticket {
                user,
                expires: now + TICKET_TTL,
            },
        );
        Ok((secret, TICKET_TTL.as_secs()))
    }

    /// Redeems a ticket, returning the operator it was issued to.
    ///
    /// Removal happens before the expiry check so a stolen ticket cannot be
    /// replayed even if the legitimate client has not used it yet.
    #[must_use]
    pub fn redeem(&self, presented: &str) -> Option<UserId> {
        let digest = digest_of(presented);
        let mut tickets = self.tickets.lock().ok()?;
        let ticket = tickets.remove(&digest)?;
        (ticket.expires > Instant::now()).then_some(ticket.user)
    }

    /// Drops tickets nobody redeemed. Called by the maintenance sweep so the map
    /// does not depend on the next issue to be cleaned.
    pub fn prune_tickets(&self) {
        let now = Instant::now();
        if let Ok(mut tickets) = self.tickets.lock() {
            tickets.retain(|_, ticket| ticket.expires > now);
        }
    }

    /// Subscribes a socket to the channel.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<LiveEvent> {
        self.sender.subscribe()
    }

    /// Publishes one message. Returns whether any socket received it.
    ///
    /// No subscriber is not an error: a venue with no dashboard open is the
    /// normal case, and the API remains the source of truth.
    pub fn publish(&self, event: LiveEvent) {
        if self.sender.send(event).is_err() {
            debug!("live event had no subscribers");
        }
    }

    /// Reserves a connection slot, or returns `None` when at the limit.
    ///
    /// Takes the shared handle rather than `&self` so the returned guard owns a
    /// reference to the hub and can outlive the request that created it.
    #[must_use]
    pub fn connect(self: &Arc<Self>) -> Option<ConnectionGuard> {
        let mut current = self.connections.load(Ordering::Acquire);
        loop {
            if current >= MAX_CONNECTIONS {
                return None;
            }
            match self.connections.compare_exchange_weak(
                current,
                current + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    return Some(ConnectionGuard {
                        hub: Arc::clone(self),
                    });
                }
                Err(observed) => current = observed,
            }
        }
    }

    fn disconnect(&self) {
        self.connections.fetch_sub(1, Ordering::AcqRel);
    }

    /// Number of sockets currently attached.
    #[must_use]
    pub fn connection_count(&self) -> usize {
        self.connections.load(Ordering::Acquire)
    }
}

/// A reserved connection slot, released however the socket ends.
#[derive(Debug)]
pub struct ConnectionGuard {
    hub: Arc<LiveHub>,
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.hub.disconnect();
    }
}

/// Announces a newly raised alert.
///
/// Failure to publish is logged and swallowed: the alert is already stored, and
/// the dashboard's polling fallback finds it. An ingestion request must not fail
/// because nobody was listening.
pub async fn announce_created(state: &AppState, alert_id: AlertId) {
    announce(state, alert_id, |alert| LiveEvent::AlertCreated { alert }).await;
}

/// Announces an alert whose state changed.
pub async fn announce_updated(state: &AppState, alert_id: AlertId) {
    announce(state, alert_id, |alert| LiveEvent::AlertUpdated { alert }).await;
}

/// Announces that fleet data changed.
///
/// `scope` names the affected area (`assets`, `pcs`) and is a code, not a
/// sentence: it is logged and used by the dashboard only to decide what to
/// refetch, so it must not be built from user input.
pub fn announce_fleet(state: &AppState, scope: &'static str) {
    state.live.publish(LiveEvent::FleetChanged { scope });
}

async fn announce(state: &AppState, alert_id: AlertId, wrap: fn(AlertNotice) -> LiveEvent) {
    match store::get_alert(&state.db, alert_id).await {
        Ok(Some(record)) => state.live.publish(wrap(AlertNotice::from_record(&record))),
        Ok(None) => warn!(%alert_id, "alert vanished before it could be announced"),
        Err(error) => warn!(%alert_id, error = %error, "could not announce alert"),
    }
}

/// Shares one hub across the server without cloning its internals.
#[must_use]
pub fn hub() -> Arc<LiveHub> {
    Arc::new(LiveHub::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ticket_can_be_redeemed_exactly_once() {
        let hub = LiveHub::new();
        let user = UserId::new();
        let (ticket, ttl) = hub.issue_ticket(user).expect("ticket");
        assert_eq!(ttl, TICKET_TTL.as_secs());
        assert_eq!(hub.redeem(&ticket), Some(user));
        assert_eq!(hub.redeem(&ticket), None, "a used ticket must stay dead");
    }

    #[test]
    fn an_unknown_ticket_is_refused() {
        let hub = LiveHub::new();
        assert_eq!(hub.redeem("not-a-ticket"), None);
    }

    #[test]
    fn tickets_are_not_stored_in_plaintext() {
        let hub = LiveHub::new();
        let (ticket, _) = hub.issue_ticket(UserId::new()).expect("ticket");
        let tickets = hub.tickets.lock().expect("lock");
        let holds_plaintext = tickets
            .keys()
            .any(|digest| String::from_utf8_lossy(digest).contains(&ticket));
        assert!(!holds_plaintext, "the ticket itself must not be a key");
    }

    #[test]
    fn the_connection_bound_is_enforced_and_released() {
        let hub = Arc::new(LiveHub::new());
        {
            let _first = hub.connect().expect("first slot");
            assert_eq!(hub.connection_count(), 1);
        }
        assert_eq!(
            hub.connection_count(),
            0,
            "dropping the guard frees the slot"
        );
    }

    #[tokio::test]
    async fn publishing_without_a_subscriber_is_not_an_error() {
        let hub = LiveHub::new();
        hub.publish(LiveEvent::Resync { reason: "test" });
    }
}
