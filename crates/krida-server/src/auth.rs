//! Authentication primitives and request extractors.
//!
//! Two independent credential systems live here:
//!
//! * **Operator sessions** — an opaque 256-bit token in an HttpOnly cookie,
//!   stored server-side as a SHA-256 digest. The server can revoke one session
//!   without touching the others, and a stolen database yields no usable token.
//! * **Agent credentials** — the same construct, but presented as a bearer token
//!   and bound to one PC record, because an agent has no cookie jar.
//!
//! Passwords are Argon2id. Nothing in this module ever logs a credential.

use argon2::Argon2;
use argon2::password_hash::{
    PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng,
};
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use chrono::{DateTime, Utc};
use krida_core::ids::{PcId, SessionId, UserId};
use krida_core::rbac::{Permission, Role};
use sha2::{Digest, Sha256};

use crate::error::ApiError;
use crate::state::AppState;

/// Name of the dashboard session cookie.
pub const SESSION_COOKIE: &str = "krida_session";

/// Length of a generated secret, in bytes.
///
/// 256 bits. Guessing is not a threat model that needs a larger number.
pub const SECRET_BYTES: usize = 32;

/// Hashes a password with Argon2id and a random salt.
///
/// # Errors
///
/// Returns an error only if the random source or the encoder fails, which
/// indicates a broken platform rather than bad input.
pub fn hash_password(password: &str) -> anyhow::Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|error| anyhow::anyhow!("password hashing failed: {error}"))
}

/// Verifies a password against a stored Argon2id hash.
///
/// A malformed stored hash is treated as non-matching rather than as an error:
/// a corrupted row must not become an authentication bypass.
#[must_use]
pub fn verify_password(password: &str, stored: &str) -> bool {
    match PasswordHash::new(stored) {
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

/// Generates a secret and its storage digest.
///
/// Returns `(presented, digest)`. Only the digest is persisted.
///
/// # Errors
///
/// Returns an error if the operating system random source fails.
pub fn generate_secret() -> anyhow::Result<(String, Vec<u8>)> {
    let mut raw = [0u8; SECRET_BYTES];
    getrandom::fill(&mut raw).map_err(|error| anyhow::anyhow!("entropy unavailable: {error}"))?;
    let presented = hex_encode(&raw);
    let digest = digest_of(&presented);
    Ok((presented, digest))
}

/// Computes the storage digest of a presented secret.
#[must_use]
pub fn digest_of(secret: &str) -> Vec<u8> {
    Sha256::digest(secret.as_bytes()).to_vec()
}

/// Lowercase hexadecimal encoding.
#[must_use]
pub fn hex_encode(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing to a String cannot fail.
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Extracts the session token from request headers.
#[must_use]
pub fn session_token_from_headers(parts: &Parts) -> Option<String> {
    let header = parts
        .headers
        .get(axum::http::header::COOKIE)?
        .to_str()
        .ok()?;
    header.split(';').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        if name.trim() == SESSION_COOKIE {
            let value = value.trim();
            if value.is_empty() {
                None
            } else {
                Some(value.to_owned())
            }
        } else {
            None
        }
    })
}

/// Extracts a bearer token from the Authorization header.
#[must_use]
pub fn bearer_token(parts: &Parts) -> Option<String> {
    let header = parts
        .headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?;
    let rest = header
        .strip_prefix("Bearer ")
        .or_else(|| header.strip_prefix("bearer "))?;
    let token = rest.trim();
    if token.is_empty() {
        None
    } else {
        Some(token.to_owned())
    }
}

/// Authenticated dashboard operator.
#[derive(Debug, Clone)]
pub struct AuthUser {
    /// Operator identifier.
    pub id: UserId,
    /// Display name.
    pub display_name: String,
    /// Email address.
    pub email: String,
    /// Role, which decides what the request may do.
    pub role: Role,
    /// The session this request belongs to.
    pub session_id: SessionId,
}

impl AuthUser {
    /// Fails unless this operator holds `permission`.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError::Forbidden`] with the missing permission named.
    pub fn require(&self, permission: Permission) -> Result<(), ApiError> {
        if self.role.can(permission) {
            Ok(())
        } else {
            Err(ApiError::Forbidden {
                permission: permission.code(),
            })
        }
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = session_token_from_headers(parts).ok_or(ApiError::Unauthorized)?;
        let digest = digest_of(&token);

        let row = crate::store::find_session(&state.db, &digest)
            .await
            .map_err(ApiError::Internal)?
            .ok_or(ApiError::Unauthorized)?;

        if !row.is_active {
            // A deactivated operator loses access immediately, not at next login.
            return Err(ApiError::Unauthorized);
        }

        let user = Self {
            id: row.user_id,
            display_name: row.display_name,
            email: row.email,
            role: row.role,
            session_id: row.session_id,
        };

        // The catalogue is enforced here, before the handler runs and therefore
        // before any body is parsed. A caller who may not use a route is told
        // `403`; waiting until the handler's own `require` would let an
        // unauthorised caller learn the request shape from a `400` first, and
        // would spend the server's parsing and validation work on it.
        //
        // The path is taken from `OriginalUri` because this extractor can run
        // inside a nested router, where axum rewrites `Uri` to strip the `/api/v1`
        // prefix. Matching the stripped path would find nothing and silently
        // enforce nothing.
        //
        // The handler keeps its `require` call as a second, local statement of
        // intent: this lookup can only add a refusal, never remove one.
        let original = parts
            .extensions
            .get::<axum::extract::OriginalUri>()
            .map_or_else(|| parts.uri.path(), |uri| uri.0.path());
        if let Some(crate::routes::catalogue::Access::Permissions(required)) =
            crate::routes::catalogue::access_for(&parts.method, original)
        {
            for permission in required {
                user.require(*permission)?;
            }
        }

        Ok(user)
    }
}

/// A valid, unrevoked agent credential without the expiry check.
///
/// Ordinary agent endpoints require [`AgentAuth`], which rejects a credential
/// older than `KRIDA_CREDENTIAL_MAX_AGE_HOURS`. Rotation is the one endpoint
/// that must accept an expired credential: the agent proves possession with
/// the secret it is replacing, and without that exception an expired
/// credential could never be rotated back into a live one.
#[derive(Debug, Clone, Copy)]
pub struct AgentCredential {
    /// The PC this credential belongs to.
    pub pc_id: PcId,
    /// When the credential was issued.
    pub issued_at: DateTime<Utc>,
}

impl FromRequestParts<AppState> for AgentCredential {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = bearer_token(parts).ok_or(ApiError::Unauthorized)?;
        let digest = digest_of(&token);

        let record = crate::store::find_agent_credential(&state.db, &digest)
            .await
            .map_err(ApiError::Internal)?
            .ok_or(ApiError::Unauthorized)?;

        Ok(Self {
            pc_id: record.pc_id,
            issued_at: record.issued_at,
        })
    }
}

/// Authenticated agent, bound to exactly one PC record.
#[derive(Debug, Clone, Copy)]
pub struct AgentAuth {
    /// The PC this credential belongs to.
    pub pc_id: PcId,
}

impl FromRequestParts<AppState> for AgentAuth {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let credential = AgentCredential::from_request_parts(parts, state).await?;

        if credential_expired(
            credential.issued_at,
            Utc::now(),
            state.config.credential_max_age,
        ) {
            return Err(ApiError::CredentialExpired);
        }

        Ok(Self {
            pc_id: credential.pc_id,
        })
    }
}

/// Whether a credential issued at `issued_at` is past the configured ceiling.
///
/// A timestamp in the future yields a negative age and is not expired; that can
/// only come from clock skew on the server itself, and treating it as expired
/// would lock out every agent until the clock was fixed.
#[must_use]
pub(crate) fn credential_expired(
    issued_at: DateTime<Utc>,
    now: DateTime<Utc>,
    max_age: std::time::Duration,
) -> bool {
    let max_age_secs = i64::try_from(max_age.as_secs()).unwrap_or(i64::MAX);
    now.signed_duration_since(issued_at) >= chrono::Duration::seconds(max_age_secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords_verify_only_when_correct() {
        let hash = hash_password("correct horse battery staple").expect("hash");
        assert!(verify_password("correct horse battery staple", &hash));
        assert!(!verify_password("correct horse battery stapl", &hash));
        assert!(!verify_password("", &hash));
    }

    #[test]
    fn the_same_password_hashes_differently_each_time() {
        let a = hash_password("same").expect("hash");
        let b = hash_password("same").expect("hash");
        assert_ne!(a, b, "salting must make hashes unique");
        assert!(verify_password("same", &a));
        assert!(verify_password("same", &b));
    }

    #[test]
    fn a_corrupt_stored_hash_never_authenticates() {
        assert!(!verify_password("anything", "not-a-phc-string"));
        assert!(!verify_password("anything", ""));
    }

    #[test]
    fn secrets_are_256_bits_and_unique() {
        let (first, digest) = generate_secret().expect("secret");
        let (second, _) = generate_secret().expect("secret");
        assert_eq!(first.len(), SECRET_BYTES * 2);
        assert_ne!(first, second);
        assert_eq!(digest, digest_of(&first));
        assert_eq!(digest.len(), 32);
    }

    #[test]
    fn digest_is_stable_and_distinguishes_inputs() {
        assert_eq!(digest_of("abc"), digest_of("abc"));
        assert_ne!(digest_of("abc"), digest_of("abd"));
    }

    #[test]
    fn credential_expiry_triggers_at_the_ceiling_and_not_before() {
        let issued = DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
            .expect("timestamp")
            .with_timezone(&Utc);
        let max_age = std::time::Duration::from_secs(24 * 3600);

        assert!(!credential_expired(
            issued,
            issued + chrono::Duration::seconds(24 * 3600 - 1),
            max_age
        ));
        assert!(credential_expired(
            issued,
            issued + chrono::Duration::seconds(24 * 3600),
            max_age
        ));
        assert!(
            !credential_expired(issued, issued - chrono::Duration::seconds(60), max_age),
            "a server clock behind the issue time must not lock agents out"
        );
    }

    #[test]
    fn hex_encoding_is_lowercase_and_fixed_width() {
        assert_eq!(hex_encode(&[0x00, 0x0f, 0xff]), "000fff");
    }
}
