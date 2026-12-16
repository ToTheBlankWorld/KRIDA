//! Login, logout and identity.

use std::net::IpAddr;
use std::sync::OnceLock;
use std::time::Duration;

use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use krida_core::rbac::Permission;
use krida_core::timestamp;
use serde::Deserialize;
use serde_json::json;
use time::Duration as TimeDuration;
use tracing::{info, warn};

use crate::auth::{AuthUser, SESSION_COOKIE, generate_secret, hash_password, verify_password};
use crate::error::{ApiError, ApiResult};
use crate::extract::{ClientAddr, JsonBody};
use crate::routes::admin::{MAX_PASSWORD_LENGTH, MIN_PASSWORD_LENGTH};
use crate::state::AppState;
use crate::store::{self, Actor, AuditTarget};

/// Maximum accepted email length, matching the practical RFC limit.
const MAX_EMAIL: usize = 254;
/// Maximum accepted password length.
///
/// Bounded because the server hashes whatever it is given: an unbounded input
/// would let a caller spend the server's CPU budget on one request.
const MAX_PASSWORD: usize = 256;

/// Routes for this module.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/password", post(change_password))
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me))
}

/// Login credentials.
///
/// `Debug` is written out by hand rather than derived. A derived `Debug`
/// would print the password, and this is the one value in the server that is
/// a live credential while it exists. The manual implementation keeps the
/// struct usable in logs and test failures without making that safe by
/// accident.
#[derive(Deserialize)]
struct LoginBody {
    email: String,
    password: String,
}

impl std::fmt::Debug for LoginBody {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LoginBody")
            .field("email", &self.email)
            .field("password", &"<redacted>")
            .finish()
    }
}

impl LoginBody {
    /// Builds a login body for tests.
    #[cfg(test)]
    const fn new(email: String, password: String) -> Self {
        Self { email, password }
    }
}

/// A self-service password change.
///
/// Like [`LoginBody`], `Debug` is hand-written so neither value can reach a log
/// line through an accidental debug print in a test or a tracing call.
#[derive(Deserialize)]
struct ChangePasswordBody {
    current_password: String,
    new_password: String,
}

impl std::fmt::Debug for ChangePasswordBody {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ChangePasswordBody")
            .field("current_password", &"<redacted>")
            .field("new_password", &"<redacted>")
            .finish()
    }
}

/// Changes the signed-in operator's password.
///
/// The current password is required even though the caller already holds a
/// session: that turns a stolen session alone into an inconvenience rather than
/// a permanent account takeover. A successful change updates the hash and
/// deletes every other session in one transaction, keeping only the session
/// that asked, so other tabs and devices are signed out at once.
async fn change_password(
    State(state): State<AppState>,
    ClientAddr(addr): ClientAddr,
    user: AuthUser,
    JsonBody(body): JsonBody<ChangePasswordBody>,
) -> ApiResult<Response> {
    if body.new_password.len() < MIN_PASSWORD_LENGTH
        || body.new_password.len() > MAX_PASSWORD_LENGTH
    {
        return Err(ApiError::invalid(
            "weak_password",
            format!(
                "The password must be between {MIN_PASSWORD_LENGTH} and {MAX_PASSWORD_LENGTH} characters."
            ),
        ));
    }

    // Same per-email budget as login, so a stolen session cannot spend Argon2
    // guessing the account's current password faster than a login attack could.
    if let Some(wait) = state.throttle.blocked_for(&user.email) {
        warn!(email = %user.email, "password change blocked by throttle");
        return Ok((
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, wait.as_secs().to_string())],
            Json(json!({
                "code": "too_many_attempts",
                "message": "Too many failed attempts. Try again later."
            })),
        )
            .into_response());
    }

    if body.current_password.is_empty() || body.current_password.len() > MAX_PASSWORD {
        state.throttle.record_failure(&user.email);
        return Err(ApiError::invalid(
            "invalid_current_password",
            "The current password is incorrect.",
        ));
    }

    let record = store::find_user_by_email(&state.db, &user.email)
        .await
        .map_err(ApiError::Internal)?
        .ok_or(ApiError::Unauthorized)?;
    if !record.is_active || record.id != user.id {
        return Err(ApiError::Unauthorized);
    }

    if !verify_password(&body.current_password, &record.password_hash) {
        state.throttle.record_failure(&user.email);
        info!(email = %user.email, "password change refused");
        return Err(ApiError::invalid(
            "invalid_current_password",
            "The current password is incorrect.",
        ));
    }
    state.throttle.clear(&user.email);

    if body.new_password == body.current_password {
        return Err(ApiError::invalid(
            "password_unchanged",
            "The new password must be different from the current password.",
        ));
    }

    let hash = hash_password(&body.new_password).map_err(ApiError::Internal)?;
    let revoked = store::update_password_and_revoke_other_sessions(
        &state.db,
        user.id,
        &hash,
        user.session_id,
    )
    .await
    .map_err(ApiError::Internal)?;

    store::record_audit(
        &state.db,
        Actor::User(user.id),
        "user.password_change",
        Some(AuditTarget {
            kind: "user",
            id: &user.id.to_string(),
        }),
        &json!({ "revoked_sessions": revoked }),
        Some(&client_ip(addr)),
    )
    .await
    .map_err(ApiError::Internal)?;

    info!(user_id = %user.id, revoked_sessions = revoked, "operator password changed");

    Ok(Json(json!({ "status": "ok" })).into_response())
}

/// Verifies a password against a throwaway hash when the account does not
/// exist.
///
/// Without this, an unknown email returns in microseconds while a known one
/// takes the full Argon2 cost, and the timing alone enumerates accounts.
fn dummy_hash() -> &'static str {
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(|| hash_password("krida-timing-equaliser").unwrap_or_else(|_| String::new()))
}

fn client_ip(addr: IpAddr) -> String {
    addr.to_string()
}

fn build_cookie(value: &str, max_age: Duration, secure: bool) -> String {
    let mut cookie = format!(
        "{SESSION_COOKIE}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}",
        max_age.as_secs()
    );
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

async fn login(
    State(state): State<AppState>,
    ClientAddr(addr): ClientAddr,
    headers: HeaderMap,
    JsonBody(body): JsonBody<LoginBody>,
) -> ApiResult<Response> {
    let email = body.email.trim().to_lowercase();
    if email.is_empty() || email.len() > MAX_EMAIL || body.password.is_empty() {
        return Err(ApiError::invalid(
            "invalid_credentials",
            "Invalid credentials.",
        ));
    }
    if body.password.len() > MAX_PASSWORD {
        return Err(ApiError::invalid(
            "invalid_credentials",
            "Invalid credentials.",
        ));
    }

    // Checked before the password is verified, so a locked-out attacker cannot
    // keep guessing and cannot lengthen their own lockout by hammering it. Only
    // a refused login that actually costs an attempt extends the lockout.
    // Checked before the password is verified, so a locked-out attacker cannot
    // keep guessing and cannot lengthen their own lockout by hammering it. Only
    // a refused login that actually spends an attempt extends the lockout.
    if let Some(wait) = state.throttle.blocked_for(&email) {
        warn!(%email, "login blocked by throttle");
        return Ok((
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, wait.as_secs().to_string())],
            Json(json!({
                "code": "too_many_attempts",
                "message": "Too many failed attempts. Try again later."
            })),
        )
            .into_response());
    }

    let user = store::find_user_by_email(&state.db, &email)
        .await
        .map_err(ApiError::Internal)?;

    let verified = match &user {
        Some(record) => verify_password(&body.password, &record.password_hash),
        None => {
            // Spend comparable time so absence of the account is not observable.
            let _ = verify_password(&body.password, dummy_hash());
            false
        }
    };

    let Some(record) = user.filter(|record| record.is_active && verified) else {
        state.throttle.record_failure(&email);
        info!(%email, "login failed");
        return Err(ApiError::Denied {
            code: "invalid_credentials",
            message: "Invalid credentials.".to_owned(),
        });
    };

    state.throttle.clear(&email);

    let (token, digest) = generate_secret().map_err(ApiError::Internal)?;
    let expires_at = timestamp::now()
        + TimeDuration::try_from(state.config.session_ttl)
            .map_err(|error| ApiError::Internal(error.into()))?;

    store::create_session(
        &state.db,
        record.id,
        &digest,
        expires_at,
        Some(&client_ip(addr)),
        headers
            .get(header::USER_AGENT)
            .and_then(|value| value.to_str().ok()),
    )
    .await
    .map_err(ApiError::Internal)?;

    store::record_login(&state.db, record.id)
        .await
        .map_err(ApiError::Internal)?;
    store::record_audit(
        &state.db,
        Actor::User(record.id),
        "auth.login",
        Some(AuditTarget {
            kind: "user",
            id: &record.id.to_string(),
        }),
        &json!({}),
        Some(&client_ip(addr)),
    )
    .await
    .map_err(ApiError::Internal)?;

    let cookie = build_cookie(&token, state.config.session_ttl, state.config.cookie_secure);
    let mut response = Json(json!({
        "user": {
            "id": record.id,
            "email": record.email,
            "display_name": record.display_name,
            "role": record.role,
        },
        "permissions": record.role.permissions(),
    }))
    .into_response();

    if let Ok(value) = HeaderValue::from_str(&cookie) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }

    Ok(response)
}

async fn logout(State(state): State<AppState>, user: AuthUser) -> ApiResult<Response> {
    store::delete_session(&state.db, user.session_id)
        .await
        .map_err(ApiError::Internal)?;
    store::record_audit(
        &state.db,
        Actor::User(user.id),
        "auth.logout",
        Some(AuditTarget {
            kind: "user",
            id: &user.id.to_string(),
        }),
        &json!({}),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    let mut response = Json(json!({ "status": "ok" })).into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_static("krida_session=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0"),
    );
    Ok(response)
}

async fn me(user: AuthUser) -> impl IntoResponse {
    Json(json!({
        "user": {
            "id": user.id,
            "email": user.email,
            "display_name": user.display_name,
            "role": user.role,
        },
        "permissions": user
            .role
            .permissions()
            .into_iter()
            .map(Permission::code)
            .collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_are_hardened_by_default() {
        let cookie = build_cookie("abc", Duration::from_secs(60), true);
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("SameSite=Strict"));
        assert!(cookie.contains("Secure"));
        assert!(cookie.contains("Path=/"));
    }

    #[test]
    fn secure_attribute_can_be_omitted_for_plain_http_lans() {
        let cookie = build_cookie("abc", Duration::from_secs(60), false);
        assert!(!cookie.contains("Secure"));
    }

    #[test]
    fn dummy_hash_is_a_real_argon2_string() {
        assert!(dummy_hash().starts_with("$argon2"));
    }

    #[test]
    fn a_login_body_never_debugs_its_password() {
        let body = LoginBody::new(
            "owner@krida.local".to_owned(),
            "hunter2-correct-horse".to_owned(),
        );
        let rendered = format!("{body:?}");
        assert!(rendered.contains("owner@krida.local"));
        assert!(
            !rendered.contains("hunter2-correct-horse"),
            "password reached Debug output: {rendered}"
        );
    }

    #[test]
    fn a_password_change_body_never_debugs_either_password() {
        let body = ChangePasswordBody {
            current_password: "current-correct-horse".to_owned(),
            new_password: "replacement-battery-staple".to_owned(),
        };
        let rendered = format!("{body:?}");
        assert!(!rendered.contains("current-correct-horse"));
        assert!(!rendered.contains("replacement-battery-staple"));
    }
}
