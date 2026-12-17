//! The worker that keeps one agent in step with its server.
//!
//! It is deliberately a state machine that does *at most one* network call per
//! [`Link::poll`], because it runs inside the same synchronous loop as device
//! monitoring: a stalled call must not stop the agent noticing a mouse being
//! unplugged. The loop ticks four times a second, which is enough for a batch a
//! second per agent while one slow request only ever costs one tick.
//!
//! The states are:
//!
//! ```text
//!            no server.url
//!   ┌────────────────────────────► Disabled
//!   │
//!   │ enrolment token, no credential
//!   ├────────────────────────────► Unenrolled ──register──┐
//!   │                                                     │
//!   │  credential on disk                                 ▼
//!   └────────────────────────────► Online ◄───────────────┘
//!                                    │
//!            401 / refused token     │
//!                                    ▼
//!                                 Rejected  (an operator must act)
//! ```
//!
//! `Rejected` is terminal for the run on purpose. An agent that keeps trying a
//! revoked credential is a load generator with a log line, and an operator who
//! revokes a PC expects the traffic to stop, not to thin out.

use std::path::PathBuf;
use std::time::SystemTime;

use krida_core::ids::PcId;
use krida_core::meta::PROTOCOL_VERSION;
use krida_core::protocol::{EventBatchRequest, HeartbeatRequest, RegisterRequest};
use krida_core::timestamp;
use time::OffsetDateTime;

use crate::config::ServerConfig;
use crate::credential::Credential;
use crate::error::AgentError;
use crate::health::HealthSnapshot;
use crate::latency::{LatencyHistogram, LatencySummary};
use crate::outbox::Outbox;
use crate::transport::{AgentApi, Backoff, Transport, TransportError};

/// Where the link stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LinkState {
    /// No server is configured. The agent monitors and queues only.
    #[default]
    Disabled,
    /// A credential is held and the server answers.
    Online,
    /// No credential yet, but an enrolment token is available.
    Unenrolled,
    /// The server refused this PC. Retrying cannot help until an operator acts.
    Rejected,
}

impl LinkState {
    /// Stable label for structured logs and the health file.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Online => "online",
            Self::Unenrolled => "unenrolled",
            Self::Rejected => "rejected",
        }
    }
}

/// Counters kept for the whole run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LinkCounters {
    /// Heartbeats the server accepted.
    pub heartbeats: u64,
    /// Event batches the server accepted.
    pub batches: u64,
    /// Events acknowledged and removed from the outbox.
    pub events: u64,
    /// Calls that failed and were scheduled for a retry.
    pub failures: u64,
    /// Successful credential rotations.
    pub rotations: u64,
}

/// What one poll did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LinkReport {
    /// The state after this poll.
    pub state: LinkState,
    /// A heartbeat was sent and accepted.
    pub heartbeated: bool,
    /// Events acknowledged in this poll.
    pub events_delivered: usize,
    /// Of those, events the server already had and refused to duplicate.
    pub duplicates: usize,
    /// A batch was sent and accepted.
    pub batch_delivered: bool,
    /// The credential was replaced in this poll.
    pub rotated: bool,
    /// A call failed in this poll.
    pub failed: bool,
    /// An enrolment happened in this poll.
    pub enrolled: bool,
}

/// One agent's connection to its server.
pub struct Link<A: AgentApi> {
    api: Option<A>,
    config: ServerConfig,
    credential: Option<Credential>,
    credential_path: PathBuf,
    state: LinkState,
    backoff: Backoff,
    next_attempt_at: Option<OffsetDateTime>,
    next_heartbeat_at: Option<OffsetDateTime>,
    /// Timestamp of the credential file, used to decide when to rotate.
    credential_written_at: Option<SystemTime>,
    /// Set when the server answered `credential_expired`: the local file clock
    /// cannot be trusted to ask for rotation, so the next poll rotates at once.
    rotation_required: bool,
    counters: LinkCounters,
    batch_latency: LatencyHistogram,
}

impl<A: AgentApi> std::fmt::Debug for Link<A> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Link")
            .field("state", &self.state)
            .field("pc", &self.credential.as_ref().map(|c| c.pc_id))
            .field("counters", &self.counters)
            .finish_non_exhaustive()
    }
}

/// The production link: a pinned HTTPS transport.
pub type AgentLink = Link<Transport>;

impl AgentLink {
    /// Opens the link, reading any credential already on disk.
    ///
    /// No network call is made here: the first [`Link::poll`] performs the
    /// enrolment if one is needed. Opening must not block a service start on a
    /// server that happens to be down.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError`] when the credential file is unreadable or cannot
    /// be unsealed. A lost credential is recoverable only by an operator, so it
    /// is reported rather than silently ignored.
    pub fn open(config: &ServerConfig, credential_path: &PathBuf) -> Result<Self, AgentError> {
        let credential = Credential::load(credential_path)?;
        let written_at = std::fs::metadata(credential_path)
            .and_then(|meta| meta.modified())
            .ok();

        let api = if config.is_enabled() {
            let transport =
                Transport::new(config, credential.as_ref().map(|c| c.secret().to_owned()))?;
            Some(transport)
        } else {
            None
        };

        let state = match (&api, &credential) {
            (None, _) => LinkState::Disabled,
            (Some(_), Some(_)) => LinkState::Online,
            (Some(_), None) => LinkState::Unenrolled,
        };

        Ok(Self {
            api,
            config: config.clone(),
            credential,
            credential_path: credential_path.clone(),
            state,
            backoff: Backoff::new(
                std::time::Duration::from_secs(config.retry_base_secs),
                std::time::Duration::from_secs(config.retry_max_secs),
            ),
            next_attempt_at: None,
            next_heartbeat_at: None,
            credential_written_at: written_at,
            rotation_required: false,
            counters: LinkCounters::default(),
            batch_latency: LatencyHistogram::default(),
        })
    }
}

impl<A: AgentApi> Link<A> {
    /// Builds a link around a test double.
    #[must_use]
    pub fn with_api(
        api: A,
        config: ServerConfig,
        credential: Option<Credential>,
        credential_path: PathBuf,
    ) -> Self {
        let state = if credential.is_some() {
            LinkState::Online
        } else {
            LinkState::Unenrolled
        };
        Self {
            api: Some(api),
            backoff: Backoff::new(
                std::time::Duration::from_secs(config.retry_base_secs),
                std::time::Duration::from_secs(config.retry_max_secs),
            ),
            config,
            credential,
            credential_path,
            state,
            next_attempt_at: None,
            next_heartbeat_at: None,
            credential_written_at: None,
            rotation_required: false,
            counters: LinkCounters::default(),
            batch_latency: LatencyHistogram::default(),
        }
    }

    /// The state as of the last poll.
    #[must_use]
    pub const fn state(&self) -> LinkState {
        self.state
    }

    /// Counters accumulated over the run.
    #[must_use]
    pub const fn counters(&self) -> LinkCounters {
        self.counters
    }

    /// Distribution of accepted batch round trips, in milliseconds.
    ///
    /// Samples are added only when the server accepted the batch, so `samples`
    /// equals [`LinkCounters::batches`]; failed attempts are counted in
    /// [`LinkCounters::failures`] instead.
    #[must_use]
    pub fn batch_latency(&self) -> LatencySummary {
        self.batch_latency.summary()
    }

    /// The full histogram, for combining several agents into one distribution.
    #[must_use]
    pub(crate) fn batch_latency_histogram(&self) -> LatencyHistogram {
        self.batch_latency.clone()
    }

    /// The PC this agent is, once enrolled.
    #[must_use]
    pub fn pc_id(&self) -> Option<PcId> {
        self.credential.as_ref().map(|credential| credential.pc_id)
    }

    /// The credential, for tests.
    #[must_use]
    pub fn credential(&self) -> Option<&Credential> {
        self.credential.as_ref()
    }

    /// Where the credential file lives.
    #[must_use]
    pub fn credential_path(&self) -> &PathBuf {
        &self.credential_path
    }

    /// Whether the link will ever do anything.
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        !matches!(self.state, LinkState::Disabled | LinkState::Rejected)
    }

    /// Performs at most one network call.
    ///
    /// The order is: enrol if there is no credential, then rotate if the
    /// credential is older than the configured age, then deliver one batch, then
    /// heartbeat if one is due. Delivery comes before liveness on purpose: a
    /// machine draining a backlog is still proving it is alive, because the
    /// server marks a PC seen on every accepted batch, and an agent that
    /// heartbeats while its queue grows is reporting the wrong thing.
    ///
    /// `uptime_secs` and `device_count` are passed in rather than read from the
    /// runtime so this stays drivable by a test with no monitor and no clock.
    pub fn poll(
        &mut self,
        now: OffsetDateTime,
        outbox: &Outbox,
        uptime_secs: u64,
        device_count: u32,
        health: Option<&HealthSnapshot>,
    ) -> LinkReport {
        let mut report = LinkReport {
            state: self.state,
            ..LinkReport::default()
        };

        if !self.is_enabled() {
            return report;
        }
        if let Some(due) = self.next_attempt_at
            && now < due
        {
            return report;
        }

        match self.state {
            LinkState::Disabled | LinkState::Rejected => return report,
            LinkState::Unenrolled => {
                self.try_enrol(now, &mut report);
            }
            LinkState::Online => {
                if self.rotation_due(now) {
                    self.try_rotate(now, &mut report);
                } else if !self.try_deliver(now, outbox, &mut report) && self.heartbeat_due(now) {
                    self.try_heartbeat(now, outbox, uptime_secs, device_count, health, &mut report);
                }
            }
        }

        report.state = self.state;
        report
    }

    fn try_enrol(&mut self, now: OffsetDateTime, report: &mut LinkReport) {
        let Some(token) = self.enrolment_token() else {
            // Enrolling needs a token; without one this is a provisioning
            // mistake an operator has to fix, not something to retry.
            tracing::error!(
                cause = "not_provisioned",
                "this PC has no credential and no server.enrollment_token; enrolment is required"
            );
            self.reject();
            report.state = self.state;
            return;
        };

        let request = RegisterRequest {
            protocol_version: PROTOCOL_VERSION,
            enrollment_token: token,
            machine_name: self
                .config
                .machine_name
                .clone()
                .unwrap_or_else(machine_name),
            os_version: os_version(),
            agent_version: env!("CARGO_PKG_VERSION").to_owned(),
        };

        let Some(api) = self.api.as_ref() else {
            return;
        };

        match api.register(&request) {
            Ok(response) => {
                let credential = Credential::new(response.pc_id, response.credential.clone());
                if let Err(error) = credential.save(&self.credential_path) {
                    // Enrolled but unable to persist. The server has already
                    // consumed the token, so the only honest recovery is to
                    // report it and let the next poll try to save again; the
                    // credential stays in memory for this run.
                    tracing::error!(
                        error = %error,
                        "the PC enrolled but the credential could not be saved"
                    );
                }
                if let Some(api) = self.api.as_mut() {
                    api.set_credential(Some(response.credential.clone()));
                }
                self.credential = Some(credential);
                self.credential_written_at = std::fs::metadata(&self.credential_path)
                    .and_then(|meta| meta.modified())
                    .ok();
                self.state = LinkState::Online;
                self.backoff.reset();
                self.next_attempt_at = None;
                self.next_heartbeat_at = Some(
                    now + time::Duration::seconds(i64::from(
                        response.heartbeat_interval_secs.max(5),
                    )),
                );
                report.enrolled = true;
                tracing::info!(
                    pc_id = %response.pc_id,
                    url = %self.config.url,
                    "enrolled with the venue server"
                );
                if self.config.enrollment_token.is_some() {
                    tracing::warn!(
                        "server.enrollment_token is still set in the configuration file; \
                         remove it now that this PC has a credential"
                    );
                }
            }
            Err(error) => self.on_failure(now, &error, report),
        }
    }

    fn try_rotate(&mut self, now: OffsetDateTime, report: &mut LinkReport) {
        let Some(api) = self.api.as_ref() else {
            return;
        };
        match api.rotate() {
            Ok(secret) => {
                let Some(pc_id) = self.credential.as_ref().map(|c| c.pc_id) else {
                    return;
                };
                let credential = Credential::new(pc_id, secret.clone());
                if let Err(error) = credential.save(&self.credential_path) {
                    // The server has already invalidated the old secret. Keeping
                    // the new one in memory is the only way this run survives;
                    // the next start reports Unauthorized and the PC needs an
                    // operator, which is why this is logged as an error.
                    tracing::error!(
                        error = %error,
                        "the credential rotated but the new value could not be saved; \
                         this PC will need re-enrolment after a restart"
                    );
                }
                if let Some(api) = self.api.as_mut() {
                    api.set_credential(Some(secret));
                }
                self.credential = Some(credential);
                self.credential_written_at = std::fs::metadata(&self.credential_path)
                    .and_then(|meta| meta.modified())
                    .ok();
                self.rotation_required = false;
                self.counters.rotations = self.counters.rotations.saturating_add(1);
                self.backoff.reset();
                self.next_attempt_at = None;
                report.rotated = true;
                tracing::info!(pc_id = %pc_id, "rotated the agent credential");
            }
            Err(error) => self.on_failure(now, &error, report),
        }
    }

    fn try_heartbeat(
        &mut self,
        now: OffsetDateTime,
        outbox: &Outbox,
        uptime_secs: u64,
        device_count: u32,
        health: Option<&HealthSnapshot>,
        report: &mut LinkReport,
    ) {
        let request = HeartbeatRequest {
            protocol_version: PROTOCOL_VERSION,
            agent_version: env!("CARGO_PKG_VERSION").to_owned(),
            uptime_secs,
            device_count,
            outbox_depth: u32::try_from(outbox.len().unwrap_or(0)).unwrap_or(u32::MAX),
            health: health.map(HealthSnapshot::to_wire_sample),
        };

        let Some(api) = self.api.as_ref() else {
            return;
        };

        match api.heartbeat(&request) {
            Ok(response) => {
                self.counters.heartbeats = self.counters.heartbeats.saturating_add(1);
                self.backoff.reset();
                self.next_attempt_at = None;
                // The server owns the cadence: a venue with many machines can
                // stretch the interval without touching every configuration file.
                let interval = i64::from(response.next_heartbeat_secs.max(5));
                self.next_heartbeat_at = Some(now + time::Duration::seconds(interval));
                report.heartbeated = true;
            }
            Err(error) => self.on_failure(now, &error, report),
        }
    }

    /// Delivers one batch.
    ///
    /// Returns whether a call was actually made, so the caller knows whether the
    /// one-call budget for this poll has been spent.
    fn try_deliver(
        &mut self,
        now: OffsetDateTime,
        outbox: &Outbox,
        report: &mut LinkReport,
    ) -> bool {
        let Some(pc_id) = self.pc_id() else {
            return false;
        };

        let batch = match outbox.peek(self.config.batch_size) {
            Ok(batch) => batch,
            Err(error) => {
                tracing::warn!(error = %error, "cannot read the outbox; delivery skipped");
                return false;
            }
        };
        if batch.is_empty() {
            return false;
        }

        let mut events = Vec::with_capacity(batch.len());
        for stored in &batch {
            match stored.event.to_device_event(pc_id) {
                Ok(event) => events.push(event),
                Err(error) => {
                    // A corrupt record would otherwise block the queue forever.
                    tracing::error!(
                        seq = stored.seq,
                        error = %error,
                        "dropping an unbuildable outbox record"
                    );
                    if let Err(error) = outbox.acknowledge_through(stored.seq) {
                        tracing::warn!(error = %error, "cannot drop a corrupt record");
                    }
                }
            }
        }
        if events.is_empty() {
            return false;
        }

        let last_seq = batch[batch.len() - 1].seq;
        let request = EventBatchRequest {
            protocol_version: PROTOCOL_VERSION,
            events,
        };

        let Some(api) = self.api.as_ref() else {
            return false;
        };

        let started = std::time::Instant::now();
        let result = api.send_batch(&request);
        let elapsed = started.elapsed();

        match result {
            Ok(response) => {
                self.batch_latency.record(elapsed);
                // A batch may be partially accepted (duplicates are already
                // stored). Everything up to the last sequence is settled, so the
                // whole batch is acknowledged either way.
                if let Err(error) = outbox.acknowledge_through(last_seq) {
                    tracing::warn!(
                        error = %error,
                        "the server accepted a batch but the outbox could not be trimmed; \
                         the events will be resent and deduplicated"
                    );
                }
                let delivered = response.accepted + response.duplicates;
                self.counters.batches = self.counters.batches.saturating_add(1);
                self.counters.events = self
                    .counters
                    .events
                    .saturating_add(u64::try_from(delivered).unwrap_or(u64::MAX));
                self.backoff.reset();
                self.next_attempt_at = None;
                report.batch_delivered = true;
                report.events_delivered = delivered;
                report.duplicates = response.duplicates;
            }
            Err(error) => self.on_failure(now, &error, report),
        }
        true
    }

    fn on_failure(&mut self, now: OffsetDateTime, error: &TransportError, report: &mut LinkReport) {
        report.failed = true;
        if error.needs_enrolment() {
            self.on_credential_rejected(now, error);
            return;
        }

        self.counters.failures = self.counters.failures.saturating_add(1);

        if matches!(error, TransportError::CredentialExpired) {
            // The credential is still ours; the server simply requires a fresh
            // one. Rotate on the next poll (short one-second pause avoids a
            // tight loop if a rotation call itself is answered this way).
            self.rotation_required = true;
            self.next_attempt_at = Some(now + time::Duration::seconds(1));
            tracing::warn!(
                error = %error,
                "the server requires the credential to be rotated; scheduling rotation"
            );
            return;
        }

        let delay = self.backoff.next_delay();
        self.next_attempt_at = Some(now + time_duration(delay));
        tracing::warn!(
            kind = error.as_str(),
            error = %error,
            retry_in_secs = delay.as_secs(),
            attempt = self.backoff.attempt(),
            "server call failed; retrying with backoff"
        );
    }

    /// Handles a credential the server no longer accepts.
    ///
    /// The sealed file is deleted so a stale secret cannot be presented again,
    /// and the link returns to [`LinkState::Unenrolled`] when a enrolment token
    /// is still available. Without a token the PC is [`LinkState::Rejected`]:
    /// silently retrying a revoked credential is exactly the behaviour an
    /// operator revoking a machine wants to stop.
    fn on_credential_rejected(&mut self, now: OffsetDateTime, error: &TransportError) {
        if let Err(remove) = Credential::delete(&self.credential_path) {
            tracing::warn!(error = %remove, "cannot remove the rejected credential");
        }
        self.credential = None;
        self.credential_written_at = None;
        self.rotation_required = false;
        if let Some(api) = self.api.as_mut() {
            api.set_credential(None);
        }

        if self.enrolment_token().is_some() {
            self.state = LinkState::Unenrolled;
            let delay = self.backoff.next_delay();
            self.next_attempt_at = Some(now + time_duration(delay));
            tracing::warn!(
                error = %error,
                "the server rejected the credential; re-enrolling with the configured token"
            );
        } else {
            tracing::error!(
                cause = "credential_rejected",
                error = %error,
                "the server rejected this PC's credential; enrolment is required"
            );
            self.reject();
        }
    }

    /// Stops the link for the rest of this run.
    ///
    /// The state is terminal, so the caller logs the cause before getting here:
    /// once `Rejected`, [`Link::poll`] makes no further calls until restart.
    fn reject(&mut self) {
        self.state = LinkState::Rejected;
    }

    fn enrolment_token(&self) -> Option<String> {
        self.config
            .enrollment_token
            .as_ref()
            .map(|token| token.trim().to_owned())
            .filter(|token| !token.is_empty())
    }

    fn heartbeat_due(&self, now: OffsetDateTime) -> bool {
        self.next_heartbeat_at.is_none_or(|due| now >= due)
    }

    /// Whether the credential is old enough to replace.
    ///
    /// Age comes from the file's modification time: the credential is written
    /// exactly once per rotation, so the timestamp is the rotation time, and
    /// nothing extra has to be stored or trusted. A server `credential_expired`
    /// answer sets `rotation_required` instead, so rotation is forced even when
    /// the local clock or file timestamp says the credential is still young.
    fn rotation_due(&self, now: OffsetDateTime) -> bool {
        if self.rotation_required {
            return true;
        }
        let Some(written) = self.credential_written_at else {
            return false;
        };
        let age = timestamp::elapsed(now, OffsetDateTime::from(written));
        age >= std::time::Duration::from_secs(self.config.rotate_after_hours * 3_600)
    }
}

fn time_duration(duration: std::time::Duration) -> time::Duration {
    time::Duration::try_from(duration).unwrap_or_else(|_| time::Duration::seconds(60))
}

/// The machine's name as the fleet will show it.
fn machine_name() -> String {
    sysinfo::System::host_name().unwrap_or_else(|| "unknown".to_owned())
}

/// The operating system description.
fn os_version() -> String {
    match (sysinfo::System::name(), sysinfo::System::os_version()) {
        (Some(name), Some(version)) => format!("{name} {version}"),
        (Some(name), None) => name,
        (None, Some(version)) => version,
        (None, None) => "unknown".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    use krida_core::event::EventKind;
    use krida_core::protocol::{EventBatchResponse, HeartbeatResponse, RegisterResponse};

    use super::*;
    use crate::outbox::{Outbox, OutboxLimits, QueuedEvent};

    /// A scripted stand-in for the venue server.
    ///
    /// Each call pops one scripted failure, and otherwise succeeds. That is
    /// enough to express "the next heartbeat is a 401" without a socket.
    struct Mock {
        pc_id: PcId,
        register_failures: RefCell<VecDeque<TransportError>>,
        heartbeat_failures: RefCell<VecDeque<TransportError>>,
        batch_failures: RefCell<VecDeque<TransportError>>,
        rotate_failures: RefCell<VecDeque<TransportError>>,
        registers: Cell<usize>,
        heartbeats: Cell<usize>,
        batches: Cell<usize>,
        delivered_events: Cell<usize>,
        lose_next_ack: Cell<bool>,
        dedup_next: Cell<bool>,
        credential: RefCell<Option<String>>,
    }

    impl Mock {
        fn new() -> Self {
            Self {
                pc_id: PcId::new(),
                register_failures: RefCell::new(VecDeque::new()),
                heartbeat_failures: RefCell::new(VecDeque::new()),
                batch_failures: RefCell::new(VecDeque::new()),
                rotate_failures: RefCell::new(VecDeque::new()),
                registers: Cell::new(0),
                heartbeats: Cell::new(0),
                batches: Cell::new(0),
                delivered_events: Cell::new(0),
                lose_next_ack: Cell::new(false),
                dedup_next: Cell::new(false),
                credential: RefCell::new(None),
            }
        }

        /// The next batch is stored by the "server" but the answer never
        /// arrives, and a replay of it is reported as duplicates.
        fn lose_next_batch_ack(&self) {
            self.lose_next_ack.set(true);
        }

        fn fail_heartbeat(&self, error: TransportError) {
            self.heartbeat_failures.borrow_mut().push_back(error);
        }

        fn fail_batch(&self, error: TransportError) {
            self.batch_failures.borrow_mut().push_back(error);
        }

        fn calls(&self) -> usize {
            self.registers.get() + self.heartbeats.get() + self.batches.get()
        }
    }

    impl AgentApi for Mock {
        fn register(&self, _request: &RegisterRequest) -> Result<RegisterResponse, TransportError> {
            if let Some(error) = self.register_failures.borrow_mut().pop_front() {
                return Err(error);
            }
            self.registers.set(self.registers.get() + 1);
            self.credential
                .borrow_mut()
                .replace("issued-secret".repeat(2));
            Ok(RegisterResponse {
                pc_id: self.pc_id,
                credential: "issued-secret".repeat(2),
                protocol_version: PROTOCOL_VERSION,
                heartbeat_interval_secs: 15,
            })
        }

        fn heartbeat(
            &self,
            _request: &HeartbeatRequest,
        ) -> Result<HeartbeatResponse, TransportError> {
            if let Some(error) = self.heartbeat_failures.borrow_mut().pop_front() {
                return Err(error);
            }
            self.heartbeats.set(self.heartbeats.get() + 1);
            Ok(HeartbeatResponse {
                server_time: timestamp::now(),
                next_heartbeat_secs: 15,
                session: None,
            })
        }

        fn send_batch(
            &self,
            request: &EventBatchRequest,
        ) -> Result<EventBatchResponse, TransportError> {
            if let Some(error) = self.batch_failures.borrow_mut().pop_front() {
                return Err(error);
            }
            if self.lose_next_ack.replace(false) {
                // The server committed the batch; the connection dropped before
                // the response reached the agent.
                self.batches.set(self.batches.get() + 1);
                self.delivered_events
                    .set(self.delivered_events.get() + request.events.len());
                self.dedup_next.set(true);
                return Err(TransportError::Network(
                    "connection closed after commit".to_owned(),
                ));
            }
            if self.dedup_next.replace(false) {
                self.batches.set(self.batches.get() + 1);
                return Ok(EventBatchResponse {
                    accepted: 0,
                    duplicates: request.events.len(),
                    rejected: 0,
                });
            }
            self.batches.set(self.batches.get() + 1);
            self.delivered_events
                .set(self.delivered_events.get() + request.events.len());
            Ok(EventBatchResponse {
                accepted: request.events.len(),
                duplicates: 0,
                rejected: 0,
            })
        }

        fn rotate(&self) -> Result<String, TransportError> {
            if let Some(error) = self.rotate_failures.borrow_mut().pop_front() {
                return Err(error);
            }
            Ok("rotated-secret".repeat(2))
        }

        fn set_credential(&mut self, credential: Option<String>) {
            self.credential.borrow_mut().clone_from(&credential);
        }
    }

    struct Scratch {
        directory: PathBuf,
    }

    impl Scratch {
        fn new(name: &str) -> Self {
            let directory =
                std::env::temp_dir().join(format!("krida-link-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&directory);
            std::fs::create_dir_all(&directory).expect("scratch");
            Self { directory }
        }

        fn credential_path(&self) -> PathBuf {
            self.directory.join("credential.bin")
        }

        fn outbox(&self) -> Outbox {
            Outbox::open(&self.directory.join("outbox.redb"), OutboxLimits::default())
                .expect("outbox")
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.directory);
        }
    }

    fn t0() -> OffsetDateTime {
        timestamp::parse("2026-03-01T12:00:00Z").expect("valid instant")
    }

    fn server(token: Option<&str>) -> ServerConfig {
        ServerConfig {
            url: "https://krida.test:8443".to_owned(),
            enrollment_token: token.map(ToOwned::to_owned),
            ..ServerConfig::default()
        }
    }

    #[test]
    fn a_disabled_link_never_calls_anything() {
        let scratch = Scratch::new("disabled");
        let outbox = scratch.outbox();
        let mut link =
            AgentLink::open(&ServerConfig::default(), &scratch.credential_path()).expect("open");
        assert_eq!(link.state(), LinkState::Disabled);
        assert!(!link.is_enabled());
        assert!(!link.poll(t0(), &outbox, 0, 0, None).failed);
        assert!(link.pc_id().is_none());
    }

    #[cfg(windows)]
    #[test]
    fn an_unenrolled_pc_enrols_then_heartbeats_then_delivers() {
        let scratch = Scratch::new("happy");
        let outbox = scratch.outbox();
        outbox
            .enqueue(&QueuedEvent::now(EventKind::AgentStarted, None, t0()))
            .expect("enqueue");

        let mock = Mock::new();
        let pc_id = mock.pc_id;
        let mut link = Link::with_api(
            mock,
            server(Some("token-token-token-token-token-")),
            None,
            scratch.credential_path(),
        );

        // First poll: enrolment, since there is no credential.
        let report = link.poll(t0(), &outbox, 1, 3, None);
        assert!(report.enrolled, "{report:?}");
        assert_eq!(link.state(), LinkState::Online);
        assert_eq!(link.pc_id(), Some(pc_id));
        assert!(
            scratch.credential_path().exists(),
            "the credential must be sealed to disk"
        );

        // Second poll: no heartbeat is due yet, so the queued event goes out.
        let report = link.poll(t0(), &outbox, 2, 3, None);
        assert!(report.batch_delivered, "{report:?}");
        assert_eq!(report.events_delivered, 1);
        assert!(
            outbox.is_empty().expect("len"),
            "an accepted batch is acknowledged"
        );
        assert!(!report.heartbeated);

        // Third poll: the interval has elapsed, so liveness is reported.
        let later = t0() + time::Duration::seconds(20);
        let report = link.poll(later, &outbox, 21, 3, None);
        assert!(report.heartbeated, "{report:?}");

        assert_eq!(link.counters().batches, 1);
        assert_eq!(link.counters().events, 1);
        assert_eq!(link.counters().heartbeats, 1);
    }

    #[cfg(windows)]
    #[test]
    fn a_revoked_credential_stops_when_no_token_is_left() {
        let scratch = Scratch::new("revoked");
        let outbox = scratch.outbox();

        // Enrol first, then revoke.
        let mock = Mock::new();
        let mut link = Link::with_api(
            mock,
            server(Some("token-token-token-token-token-")),
            None,
            scratch.credential_path(),
        );
        link.poll(t0(), &outbox, 0, 0, None);

        // Break the token so the re-enrolment path cannot be taken.
        link.config.enrollment_token = None;
        link.api
            .as_ref()
            .expect("api")
            .fail_heartbeat(TransportError::Unauthorized);

        let later = t0() + time::Duration::seconds(20);
        let report = link.poll(later, &outbox, 20, 0, None);
        assert!(report.failed);
        assert_eq!(link.state(), LinkState::Rejected, "{report:?}");
        assert!(
            !scratch.credential_path().exists(),
            "a rejected credential must not be kept"
        );

        // Rejected is terminal: the next poll must not touch the network.
        let calls_before = link.api.as_ref().expect("api").calls();
        let report = link.poll(later + time::Duration::seconds(3_600), &outbox, 0, 0, None);
        assert!(!report.failed);
        assert_eq!(link.api.as_ref().expect("api").calls(), calls_before);
    }

    #[cfg(windows)]
    #[test]
    fn a_rejected_credential_re_enrols_while_a_token_remains() {
        let scratch = Scratch::new("re enrol");
        let outbox = scratch.outbox();

        let mock = Mock::new();
        let pc_id = mock.pc_id;
        let mut link = Link::with_api(
            mock,
            server(Some("token-token-token-token-token-")),
            None,
            scratch.credential_path(),
        );
        link.poll(t0(), &outbox, 0, 0, None);
        assert_eq!(link.state(), LinkState::Online);

        link.api
            .as_ref()
            .expect("api")
            .fail_heartbeat(TransportError::Unauthorized);
        let later = t0() + time::Duration::seconds(20);
        link.poll(later, &outbox, 20, 0, None);
        assert_eq!(link.state(), LinkState::Unenrolled);

        // The backoff delays the second attempt; once it elapses, the token that
        // is still configured is used to enrol again.
        let after_backoff = later + time::Duration::seconds(120);
        let report = link.poll(after_backoff, &outbox, 0, 0, None);
        assert!(report.enrolled, "{report:?}");
        assert_eq!(link.state(), LinkState::Online);
        assert_eq!(link.pc_id(), Some(pc_id));
    }

    #[cfg(windows)]
    #[test]
    fn a_network_failure_defers_the_next_attempt() {
        let scratch = Scratch::new("backoff");
        let outbox = scratch.outbox();

        let mock = Mock::new();
        let mut link = Link::with_api(
            mock,
            server(Some("token-token-token-token-token-")),
            None,
            scratch.credential_path(),
        );
        link.poll(t0(), &outbox, 0, 0, None);

        link.api
            .as_ref()
            .expect("api")
            .fail_batch(TransportError::Network("connection refused".to_owned()));
        outbox
            .enqueue(&QueuedEvent::now(EventKind::AgentStarted, None, t0()))
            .expect("enqueue");

        let report = link.poll(t0(), &outbox, 0, 0, None);
        assert!(report.failed, "{report:?}");
        assert_eq!(link.counters().failures, 1);
        assert!(
            !outbox.is_empty().expect("len"),
            "a failed batch stays queued"
        );

        // Held events are not retried inside the backoff window.
        let calls_before = link.api.as_ref().expect("api").calls();
        link.poll(t0() + time::Duration::seconds(1), &outbox, 0, 0, None);
        assert_eq!(link.api.as_ref().expect("api").calls(), calls_before);

        // After the window the batch is retried and accepted.
        let report = link.poll(t0() + time::Duration::seconds(120), &outbox, 0, 0, None);
        assert!(report.batch_delivered, "{report:?}");
        assert!(outbox.is_empty().expect("len"));
    }

    #[cfg(windows)]
    #[test]
    fn a_lost_acknowledgement_replays_the_batch_and_reports_duplicates() {
        let scratch = Scratch::new("lost ack");
        let outbox = scratch.outbox();

        let mock = Mock::new();
        let mut link = Link::with_api(
            mock,
            server(Some("token-token-token-token-token-")),
            None,
            scratch.credential_path(),
        );
        link.poll(t0(), &outbox, 0, 0, None);

        outbox
            .enqueue(&QueuedEvent::now(EventKind::AgentStarted, None, t0()))
            .expect("enqueue");
        outbox
            .enqueue(&QueuedEvent::now(EventKind::AgentStopped, None, t0()))
            .expect("enqueue");

        // The first attempt is committed server-side but the answer is lost.
        link.api.as_ref().expect("api").lose_next_batch_ack();
        let report = link.poll(t0(), &outbox, 0, 0, None);
        assert!(report.failed, "{report:?}");
        assert_eq!(
            outbox.len().expect("len"),
            2,
            "an unacknowledged batch stays in the outbox and will be replayed"
        );

        let report = link.poll(t0() + time::Duration::seconds(120), &outbox, 0, 0, None);
        assert!(report.batch_delivered, "{report:?}");
        assert_eq!(report.duplicates, 2, "{report:?}");
        assert!(outbox.is_empty().expect("len"));
        assert_eq!(link.counters().events, 2, "duplicates settle the batch");
        assert_eq!(
            link.counters().batches,
            1,
            "only the accepted attempt counts as a delivered batch"
        );
    }

    #[cfg(windows)]
    #[test]
    fn an_unprovisioned_pc_is_rejected_rather_than_retried() {
        let scratch = Scratch::new("no token");
        let outbox = scratch.outbox();
        let mock = Mock::new();
        let mut link = Link::with_api(mock, server(None), None, scratch.credential_path());

        let report = link.poll(t0(), &outbox, 0, 0, None);
        assert!(!report.enrolled);
        assert_eq!(link.state(), LinkState::Rejected);
        assert_eq!(link.api.as_ref().expect("api").calls(), 0);
    }

    #[cfg(windows)]
    #[test]
    fn a_server_expired_credential_is_rotated_instead_of_rejected() {
        let scratch = Scratch::new("server expired");
        let outbox = scratch.outbox();
        let pc_id = PcId::new();
        let credential = Credential::new(pc_id, "old-secret".repeat(3));
        credential.save(&scratch.credential_path()).expect("save");

        let mock = Mock::new();
        mock.fail_heartbeat(TransportError::CredentialExpired);
        let mut link = Link::with_api(
            mock,
            server(None),
            Some(credential),
            scratch.credential_path(),
        );

        // First poll: the server refuses the credential but keeps the PC
        // enrolled, so the agent must keep the secret and schedule rotation.
        let report = link.poll(t0(), &outbox, 0, 0, None);
        assert!(report.failed, "{report:?}");
        assert!(!report.rotated);
        assert_eq!(link.state(), LinkState::Online);
        assert_eq!(link.pc_id(), Some(pc_id));
        assert!(
            scratch.credential_path().exists(),
            "an expired credential must not be deleted like a revoked one"
        );
        assert_eq!(link.counters().rotations, 0);

        // The server-imposed rotation happens on the next poll after the
        // short pause, even though the local file age says it is not due.
        let report = link.poll(t0() + time::Duration::seconds(2), &outbox, 0, 0, None);
        assert!(report.rotated, "{report:?}");
        assert_eq!(link.state(), LinkState::Online);
        assert_eq!(link.counters().rotations, 1);
        let rotated = Credential::load(&scratch.credential_path())
            .expect("load")
            .expect("present");
        assert_eq!(
            rotated.secret(),
            "rotated-secret".repeat(2),
            "the replacement credential must be what is stored on disk"
        );
        assert!(
            !report.failed,
            "a successful rotation is not reported as a failed poll"
        );
    }

    #[cfg(windows)]
    #[test]
    fn batch_latency_counts_only_accepted_batches() {
        let scratch = Scratch::new("batch latency");
        let outbox = scratch.outbox();

        let mock = Mock::new();
        let mut link = Link::with_api(
            mock,
            server(Some("token-token-token-token-token-")),
            None,
            scratch.credential_path(),
        );
        link.poll(t0(), &outbox, 0, 0, None);
        assert_eq!(link.batch_latency().samples, 0);

        outbox
            .enqueue(&QueuedEvent::now(EventKind::AgentStarted, None, t0()))
            .expect("enqueue");
        link.api
            .as_ref()
            .expect("api")
            .fail_batch(TransportError::Network("connection refused".to_owned()));
        let report = link.poll(t0(), &outbox, 0, 0, None);
        assert!(report.failed, "{report:?}");
        assert_eq!(
            link.batch_latency().samples,
            0,
            "a failed attempt is not an accepted batch latency"
        );

        let report = link.poll(t0() + time::Duration::seconds(120), &outbox, 0, 0, None);
        assert!(report.batch_delivered, "{report:?}");
        let latency = link.batch_latency();
        assert_eq!(latency.samples, 1);
        assert_eq!(latency.samples, link.counters().batches);
        assert!(latency.min_ms <= latency.p50_ms);
        assert!(latency.p50_ms <= latency.p95_ms);
        assert!(latency.p95_ms <= latency.p99_ms);
        assert!(latency.p99_ms <= latency.max_ms);
        let histogram = link.batch_latency_histogram();
        assert_eq!(histogram.summary(), latency);
    }

    #[cfg(windows)]
    #[test]
    fn an_old_credential_is_rotated_and_replaced_on_disk() {
        let scratch = Scratch::new("rotate");
        let outbox = scratch.outbox();
        let credential = Credential::new(PcId::new(), "old-secret".repeat(3));
        credential.save(&scratch.credential_path()).expect("save");

        let mock = Mock::new();
        let mut link = Link::with_api(
            mock,
            ServerConfig {
                rotate_after_hours: 1,
                ..server(None)
            },
            Some(credential),
            scratch.credential_path(),
        );
        // Pretend the credential is two hours old, and poll from a moment after
        // it was written: the injected clock has to be consistent with the file.
        let written = SystemTime::now() - std::time::Duration::from_secs(7_200);
        link.credential_written_at = Some(written);
        let now = OffsetDateTime::from(written) + time::Duration::seconds(7_300);

        let report = link.poll(now, &outbox, 0, 0, None);
        assert!(report.rotated, "{report:?}");
        assert_eq!(link.counters().rotations, 1);

        let written = Credential::load(&scratch.credential_path())
            .expect("load")
            .expect("present");
        assert_eq!(written.secret(), "rotated-secret".repeat(2));
    }
}
