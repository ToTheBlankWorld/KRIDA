//! The authenticated link to the venue server.
//!
//! Three properties matter here, and each has a test:
//!
//! * **Only this venue's server is trusted.** The agent is given the venue CA
//!   certificate and uses it as its *only* root. A certificate signed by
//!   anything else fails the handshake, including one signed by a public CA.
//! * **The credential identifies the PC.** The bearer token comes from the
//!   enrolment response, is sealed at rest by DPAPI, and is never logged. The
//!   server derives the PC from the token, so a compromised agent cannot claim
//!   to be another machine.
//! * **A failure has a next action.** Every error classification below decides
//!   whether the caller retries with backoff, re-enrols, or stops: an agent that
//!   retries a revoked credential forever is a load generator, not a monitor.
//!
//! [`AgentApi`] exists so the scheduling logic in [`crate::link`] can be tested
//! against every failure mode without a server, a socket or a certificate.

use std::fs;
use std::time::Duration;

use krida_core::protocol::{
    ApiError as WireError, EventBatchRequest, EventBatchResponse, HeartbeatRequest,
    HeartbeatResponse, RegisterRequest, RegisterResponse,
};
use serde::de::DeserializeOwned;
use tracing::debug;

use crate::config::ServerConfig;
use crate::error::AgentError;

/// Base path every agent endpoint lives under.
const API_ROOT: &str = "/api/v1";

/// How the agent should react to a failed call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    /// The credential is missing, revoked or unknown. Retrying cannot help:
    /// the PC must be enrolled again by an operator.
    Unauthorized,
    /// The server accepted the credential's identity but refuses it until it is
    /// rotated (the server's credential age ceiling was reached). The agent
    /// keeps the credential and calls `rotate` next; it does not re-enrol.
    CredentialExpired,
    /// The server understood the request and refused it at the application
    /// layer, for example an expired enrolment token.
    Refused {
        /// Machine-readable code from the error envelope.
        code: String,
        /// Human-readable message from the error envelope.
        message: String,
    },
    /// The request never produced an answer: DNS, TCP, TLS handshake or
    /// timeout. Always worth retrying with backoff.
    Network(String),
    /// An answer arrived that this agent cannot use.
    Protocol(String),
}

impl TransportError {
    /// Whether retrying the same request can succeed later.
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        !matches!(
            self,
            Self::Unauthorized | Self::CredentialExpired | Self::Refused { .. }
        )
    }

    /// Whether the agent must be re-provisioned rather than retried.
    #[must_use]
    pub fn needs_enrolment(&self) -> bool {
        match self {
            Self::Unauthorized => true,
            Self::CredentialExpired => false,
            Self::Refused { code, .. } => code == "invalid_enrollment_token",
            _ => false,
        }
    }

    /// Stable label for structured logs.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Unauthorized => "unauthorized",
            Self::CredentialExpired => "credential_expired",
            Self::Refused { .. } => "refused",
            Self::Network(_) => "network",
            Self::Protocol(_) => "protocol",
        }
    }
}

impl std::fmt::Display for TransportError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unauthorized => write!(formatter, "the server rejected the agent credential"),
            Self::CredentialExpired => {
                write!(
                    formatter,
                    "the server requires the agent credential to be rotated"
                )
            }
            Self::Refused { code, message } => write!(formatter, "{code}: {message}"),
            Self::Network(detail) => write!(formatter, "network error: {detail}"),
            Self::Protocol(detail) => write!(formatter, "protocol error: {detail}"),
        }
    }
}

impl std::error::Error for TransportError {}

impl From<TransportError> for AgentError {
    fn from(error: TransportError) -> Self {
        Self::Runtime(format!("transport: {error}"))
    }
}

/// The calls an enrolled agent makes.
///
/// A trait rather than inherent methods so that [`crate::link::Link`] can be
/// driven by a test double: the interesting behaviour there is what the agent
/// does with a 401, not how reqwest spells one.
pub trait AgentApi {
    /// Exchanges a one-time enrolment token for a credential. No other call
    /// is made without one.
    ///
    /// # Errors
    ///
    /// Returns a [`TransportError`] classification of the failure.
    fn register(&self, request: &RegisterRequest) -> Result<RegisterResponse, TransportError>;

    /// Reports liveness and asks for the next interval.
    ///
    /// # Errors
    ///
    /// Returns a [`TransportError`] classification of the failure.
    fn heartbeat(&self, request: &HeartbeatRequest) -> Result<HeartbeatResponse, TransportError>;

    /// Uploads a batch of events.
    ///
    /// # Errors
    ///
    /// Returns a [`TransportError`] classification of the failure.
    fn send_batch(&self, request: &EventBatchRequest)
    -> Result<EventBatchResponse, TransportError>;

    /// Replaces the credential and returns the new secret.
    ///
    /// # Errors
    ///
    /// Returns a [`TransportError`] classification of the failure.
    fn rotate(&self) -> Result<String, TransportError>;

    /// Installs the credential future calls will present.
    ///
    /// Part of the trait rather than an inherent method so the scheduler can
    /// keep its transport in step without a second bound; a test double ignores
    /// it.
    fn set_credential(&mut self, credential: Option<String>);
}

/// A pinned HTTPS client for one server.
#[derive(Debug)]
pub struct Transport {
    client: reqwest::blocking::Client,
    base_url: String,
    credential: Option<String>,
}

impl Transport {
    /// Builds a client that trusts exactly one certificate.
    ///
    /// # Errors
    ///
    /// Returns [`AgentError::Config`] when the CA file is unreadable or is not a
    /// certificate, and [`AgentError::Runtime`] when the HTTP client cannot be
    /// built.
    pub fn new(server: &ServerConfig, credential: Option<String>) -> Result<Self, AgentError> {
        Ok(Self {
            client: build_client(server)?,
            base_url: base_url(server)?,
            credential,
        })
    }

    /// The base URL this transport talks to, for logs.
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    fn url(&self, path: &str) -> String {
        format!("{}{API_ROOT}{path}", self.base_url)
    }

    fn post<T: serde::Serialize>(
        &self,
        path: &str,
        body: &T,
        authenticated: bool,
    ) -> Result<reqwest::blocking::Response, TransportError> {
        let mut request = self.client.post(self.url(path)).json(body);
        if authenticated {
            let credential = self.credential.as_deref().ok_or_else(|| {
                TransportError::Protocol("no credential to authenticate with".to_owned())
            })?;
            request = request.bearer_auth(credential);
        }
        // The round trip is logged on both outcomes: "the server is slow" and
        // "the server never answered" are different operator actions, and the
        // elapsed time is only trustworthy if it is measured where the request
        // is made rather than inferred from log timestamps afterwards.
        let started = std::time::Instant::now();
        let result = request.send();
        debug!(
            path,
            elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            answered = result.is_ok(),
            "server call"
        );
        result.map_err(|error| TransportError::Network(describe(&error)))
    }
}

/// Renders a `reqwest` failure with its whole cause chain.
///
/// `reqwest::Error`'s own `Display` stops at "error sending request", which is
/// true of a DNS failure, a refused connection and an untrusted certificate
/// alike. The cause chain is where the operator's next action lives — a
/// certificate problem means the CA file is wrong, a refused connection means
/// the server is down — so it is included in the message.
fn describe(error: &reqwest::Error) -> String {
    let mut message = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        message.push_str(": ");
        message.push_str(&cause.to_string());
        source = cause.source();
    }
    message
}

impl AgentApi for Transport {
    fn register(&self, request: &RegisterRequest) -> Result<RegisterResponse, TransportError> {
        decode(self.post("/agent/register", request, false)?)
    }

    fn heartbeat(&self, request: &HeartbeatRequest) -> Result<HeartbeatResponse, TransportError> {
        decode(self.post("/agent/heartbeat", request, true)?)
    }

    fn send_batch(
        &self,
        request: &EventBatchRequest,
    ) -> Result<EventBatchResponse, TransportError> {
        decode(self.post("/agent/events", request, true)?)
    }

    fn rotate(&self) -> Result<String, TransportError> {
        #[derive(serde::Deserialize)]
        struct Rotated {
            credential: String,
        }

        let response = self.post("/agent/credential/rotate", &serde_json::json!({}), true)?;
        let rotated: Rotated = decode(response)?;
        Ok(rotated.credential)
    }

    fn set_credential(&mut self, credential: Option<String>) {
        self.credential = credential;
    }
}

fn base_url(server: &ServerConfig) -> Result<String, AgentError> {
    let url = server.url.trim().trim_end_matches('/');
    if url.is_empty() {
        return Err(AgentError::Config(
            "server.url is empty but the transport is enabled".to_owned(),
        ));
    }
    Ok(url.to_owned())
}

/// Builds a client that trusts the venue CA and nothing else.
fn build_client(server: &ServerConfig) -> Result<reqwest::blocking::Client, AgentError> {
    let ca_path = server.ca_cert.as_ref().ok_or_else(|| {
        AgentError::Config("server.ca_cert is required for a TLS connection".to_owned())
    })?;

    let pem = fs::read(ca_path).map_err(|error| {
        AgentError::Config(format!(
            "cannot read the pinned CA certificate {}: {error}",
            ca_path.display()
        ))
    })?;

    let root = reqwest::Certificate::from_pem(&pem).map_err(|error| {
        AgentError::Config(format!(
            "{} is not a PEM certificate: {error}",
            ca_path.display()
        ))
    })?;

    let mut builder = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(server.request_timeout_secs))
        // Only this certificate is trusted. Without the `_only` form, the
        // client would also accept anything the operating system trusts, and
        // pinning would be advisory rather than enforced.
        .tls_certs_only([root]);

    // A loopback URL is a developer's own machine; anything else must be TLS
    // even if the URL says otherwise, so a misconfigured config file cannot
    // silently downgrade a venue to plaintext.
    if !is_loopback_url(&server.url) {
        builder = builder.https_only(true);
    }

    if let Some(raw) = &server.local_address {
        let address: std::net::IpAddr = raw.parse().map_err(|error| {
            AgentError::Config(format!(
                "server.local_address {raw:?} is not an IP address: {error}"
            ))
        })?;
        builder = builder.local_address(address);
    }

    builder
        .build()
        .map_err(|error| AgentError::Runtime(format!("cannot build the HTTP client: {error}")))
}

fn is_loopback_url(url: &str) -> bool {
    let Some(rest) = url.split_once("://").map(|(_, rest)| rest) else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or_default();

    // An IPv6 literal is bracketed, and its own colons must not be mistaken for
    // the port separator.
    let host = if let Some(bracketed) = authority.strip_prefix('[') {
        match bracketed.split_once(']') {
            Some((host, _)) => host,
            None => return false,
        }
    } else {
        authority.split(':').next().unwrap_or_default()
    };

    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

fn decode<T: DeserializeOwned>(response: reqwest::blocking::Response) -> Result<T, TransportError> {
    let status = response.status();
    let body = response
        .text()
        .map_err(|error| TransportError::Network(describe(&error)))?;

    if status.is_success() {
        return serde_json::from_str(&body)
            .map_err(|error| TransportError::Protocol(error.to_string()));
    }

    Err(classify_failure(status, &body))
}

/// Maps a non-success HTTP response to the agent's failure classification.
///
/// A 401 is usually a revoked or unknown credential, which is terminal until
/// re-enrolment. The single exception is the server's `credential_expired`
/// code: the server recognises the credential but requires rotation before it
/// accepts ordinary calls, so the agent must keep the secret and rotate rather
/// than delete it.
fn classify_failure(status: reqwest::StatusCode, body: &str) -> TransportError {
    if status == reqwest::StatusCode::UNAUTHORIZED {
        if let Ok(error) = serde_json::from_str::<WireError>(body)
            && error.code == "credential_expired"
        {
            return TransportError::CredentialExpired;
        }
        return TransportError::Unauthorized;
    }

    // The server answers every other refusal with the same envelope, so a
    // refused request keeps its machine-readable code instead of collapsing
    // into "400".
    if let Ok(error) = serde_json::from_str::<WireError>(body) {
        return TransportError::Refused {
            code: error.code,
            message: error.message,
        };
    }

    TransportError::Protocol(format!(
        "HTTP {} with an unrecognised body",
        status.as_u16()
    ))
}

/// Exponential backoff with jitter.
///
/// Jitter matters at scale: a server that comes back after an outage would
/// otherwise receive every agent's retry in the same instant.
#[derive(Debug, Clone)]
pub struct Backoff {
    attempt: u32,
    base: Duration,
    max: Duration,
    seed: u64,
}

impl Backoff {
    /// Creates a backoff starting at `base` and capped at `max`.
    ///
    /// The jitter sequence is seeded from the clock and the process id, so two
    /// agents started from the same image do not retry in lockstep.
    #[must_use]
    pub fn new(base: Duration, max: Duration) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.subsec_nanos() as u64)
            .unwrap_or(0x5DEE_CE66);
        Self::with_seed(base, max, nanos ^ u64::from(std::process::id()))
    }

    fn with_seed(base: Duration, max: Duration, seed: u64) -> Self {
        Self {
            attempt: 0,
            base,
            max,
            seed: seed | 1,
        }
    }

    /// Clears the penalty after a successful call.
    pub fn reset(&mut self) {
        self.attempt = 0;
    }

    /// Returns the delay before the next attempt and advances the schedule.
    pub fn next_delay(&mut self) -> Duration {
        let exponent = self.attempt.min(16);
        let scaled = self.base.saturating_mul(1u32 << exponent);
        let capped = scaled.min(self.max);

        // xorshift64: deterministic, no dependency, and the sequence only has to
        // be uncorrelated between agents, not cryptographic.
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        let fraction = (self.seed >> 11) as f64 / (1u64 << 53) as f64;
        let factor = 0.75 + fraction * 0.5;

        self.attempt = self.attempt.saturating_add(1);
        capped.mul_f64(factor)
    }

    /// How many attempts have been made since the last reset.
    #[must_use]
    pub const fn attempt(&self) -> u32 {
        self.attempt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_and_stops_at_the_cap() {
        let mut backoff = Backoff::new(Duration::from_secs(1), Duration::from_secs(30));
        let mut previous = Duration::ZERO;
        for _ in 0..12 {
            let delay = backoff.next_delay();
            assert!(
                delay >= Duration::from_millis(750),
                "{delay:?} below the jitter floor"
            );
            assert!(
                delay <= Duration::from_secs(38),
                "{delay:?} above the cap plus jitter"
            );
            previous = delay;
        }
        assert!(
            previous >= Duration::from_secs(20),
            "the cap must be reached"
        );
    }

    #[test]
    fn jitter_keeps_two_agents_apart() {
        let mut first = Backoff::with_seed(Duration::from_secs(1), Duration::from_secs(60), 11);
        let mut second = Backoff::with_seed(Duration::from_secs(1), Duration::from_secs(60), 12);
        for _ in 0..4 {
            first.next_delay();
            second.next_delay();
        }
        // Same schedule, different jitter draws: a fleet does not retry in step.
        let a = first.next_delay();
        let b = second.next_delay();
        assert_ne!(a, b);
    }

    #[test]
    fn a_credential_failure_is_not_retried() {
        assert!(!TransportError::Unauthorized.is_retryable());
        assert!(TransportError::Unauthorized.needs_enrolment());
        assert!(TransportError::Network("timeout".to_owned()).is_retryable());
        assert!(
            !TransportError::Refused {
                code: "invalid_enrollment_token".to_owned(),
                message: String::new(),
            }
            .is_retryable()
        );
    }

    #[test]
    fn an_expired_credential_is_rotated_not_re_enrolled() {
        assert!(!TransportError::CredentialExpired.is_retryable());
        assert!(!TransportError::CredentialExpired.needs_enrolment());
        assert_eq!(
            TransportError::CredentialExpired.as_str(),
            "credential_expired"
        );
    }

    #[test]
    fn a_401_expired_code_is_distinguished_from_a_dead_credential() {
        let expired = r#"{"code":"credential_expired","message":"rotate"}"#;
        let revoked = r#"{"code":"unauthorized","message":"Authentication required."}"#;
        let token = r#"{"code":"invalid_enrollment_token","message":"bad"}"#;

        assert_eq!(
            classify_failure(reqwest::StatusCode::UNAUTHORIZED, expired),
            TransportError::CredentialExpired
        );
        assert_eq!(
            classify_failure(reqwest::StatusCode::UNAUTHORIZED, revoked),
            TransportError::Unauthorized
        );
        assert_eq!(
            classify_failure(reqwest::StatusCode::UNAUTHORIZED, "not json"),
            TransportError::Unauthorized
        );
        assert!(matches!(
            classify_failure(reqwest::StatusCode::BAD_REQUEST, token),
            TransportError::Refused { code, .. } if code == "invalid_enrollment_token"
        ));
        assert!(matches!(
            classify_failure(reqwest::StatusCode::INTERNAL_SERVER_ERROR, "oops"),
            TransportError::Protocol(_)
        ));
    }

    #[test]
    fn loopback_detection_covers_the_three_spellings() {
        assert!(is_loopback_url("http://127.0.0.1:8080"));
        assert!(is_loopback_url("https://localhost:8443"));
        assert!(is_loopback_url("https://[::1]:8443"));
        assert!(!is_loopback_url("https://krida.lan:8443"));
        assert!(!is_loopback_url("https://192.168.1.10:8443"));
        assert!(!is_loopback_url("https://127.0.0.1.example.com"));
    }

    #[test]
    fn endpoints_live_under_the_versioned_api_root() {
        let server = ServerConfig::default();
        let transport = Transport {
            client: reqwest::blocking::Client::new(),
            base_url: "https://krida.lan:8443".to_owned(),
            credential: Some("secret".to_owned()),
        };
        assert_eq!(
            transport.url("/agent/heartbeat"),
            "https://krida.lan:8443/api/v1/agent/heartbeat"
        );
        assert!(!server.is_enabled());
    }
}
