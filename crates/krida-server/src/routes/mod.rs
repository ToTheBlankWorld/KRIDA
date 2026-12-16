//! HTTP surface.

pub mod account;
pub mod admin;
pub mod agent;
pub mod alerts;
pub mod assets;
pub mod catalogue;
pub mod events;
pub mod fleet;
pub mod history;
pub mod live;
pub mod sessions;
pub mod settings;
pub mod web;

use std::time::Duration;

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, Request, StatusCode, Uri, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use krida_core::meta::{PRODUCT_NAME, VERSION};
use krida_core::protocol::ApiError as ApiErrorBody;
use serde_json::json;
use tower_http::compression::CompressionLayer;
use tower_http::compression::predicate::{Predicate, SizeAbove};
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::{MakeSpan, TraceLayer};

use crate::state::AppState;

/// Maximum accepted request body.
///
/// An event batch of the maximum size is a few hundred kilobytes; anything
/// larger is not a legitimate agent request.
pub const MAX_BODY_BYTES: usize = 512 * 1024;

/// Request timeout.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// Builds the application router.
pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .merge(account::router())
        .merge(agent::router())
        .merge(fleet::router())
        .merge(assets::router())
        .merge(alerts::router())
        .merge(events::router())
        .merge(history::router())
        .merge(admin::router())
        .merge(sessions::router())
        .merge(settings::router())
        .merge(live::router());

    Router::new()
        .route("/healthz", get(health))
        .nest("/api/v1", api)
        .fallback(web::spa)
        // Innermost first. The body limit must wrap the handlers (so their
        // extractors read a bounded body) while the limiter sits outside it, so
        // an oversized request still spends a token instead of being free.
        .layer(RequestBodyLimitLayer::new(MAX_BODY_BYTES))
        // A declared oversize is refused before a single body byte is buffered.
        // The streaming limit above stays as the backstop for a body that
        // declares no length; there the extractor reports the failure itself.
        .layer(middleware::from_fn(reject_oversized))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            REQUEST_TIMEOUT,
        ))
        .layer(TraceLayer::new_for_http().make_span_with(RequestSpan))
        // Only the dashboard assets marked by `web::asset_response` are
        // compressed, and only when the client negotiates gzip. API responses
        // keep their unencoded contract.
        .layer(
            CompressionLayer::new()
                .compress_when(SizeAbove::new(web::MIN_COMPRESS_BYTES).and(web::should_compress)),
        )
        .layer(middleware::from_fn_with_state(
            state.clone(),
            crate::ratelimit::guard,
        ))
        // Outermost, so every answer — including a `429`, a `413` and a
        // timeout — carries the same defensive headers.
        .layer(middleware::from_fn_with_state(
            state.clone(),
            security_headers,
        ))
        .with_state(state)
}

/// Liveness probe.
///
/// Reports only what a caller outside the trust boundary may know: that the
/// process is up and which contract it speaks. It deliberately does not touch
/// the database, so a saturated pool does not make the process look dead to a
/// supervisor that would otherwise restart it.
async fn health() -> impl IntoResponse {
    Json(json!({
        "product": PRODUCT_NAME,
        "version": VERSION,
        "protocol_version": krida_core::meta::PROTOCOL_VERSION,
        "status": "ok",
    }))
}

pub(crate) async fn not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(ApiErrorBody {
            code: "not_found".to_owned(),
            message: "No such endpoint.".to_owned(),
        }),
    )
        .into_response()
}

/// Policy for JSON responses: nothing may be loaded at all.
const API_CSP: &str = "default-src 'none'; frame-ancestors 'none'; base-uri 'none'";

/// Policy for the dashboard document.
///
/// Scripts are same-origin files only: the build emits no inline script, and
/// neither does the application. `style-src` allows inline styles because Radix
/// positions popovers with a `style` attribute; a style attribute cannot execute
/// script, and allowing it is the difference between a working dropdown and a
/// menu rendered in the top-left corner. `connect-src 'self'` covers the
/// same-origin WebSocket because `ws:` inherits the page's origin policy.
const APP_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
     img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; \
     base-uri 'none'; frame-ancestors 'none'; form-action 'self'";

/// Refuses a body whose declared length exceeds [`MAX_BODY_BYTES`].
///
/// Without this, an over-cap body is still refused — the streaming limit sees to
/// that — but the caller is told `400 Bad Request`, because the JSON extractor
/// reports a failed body read as a malformed request. `413` is the true answer,
/// and an operator (or an agent) reading it knows the fix is to send less, not to
/// fix the payload. Only the declared length is inspected here; a body that
/// declares nothing is bounded by the streaming limit instead, and a client that
/// lies about its length gets no further than that limit.
async fn reject_oversized(request: Request<Body>, next: Next) -> Response {
    let declared = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    if declared.is_some_and(|length| length > MAX_BODY_BYTES as u64) {
        let mut response = (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({
                "code": "payload_too_large",
                "message": format!("Request bodies are limited to {MAX_BODY_BYTES} bytes."),
            })),
        )
            .into_response();
        // The caller may still be uploading. Closing the connection is the only
        // way to stop it without reading the body we just refused.
        response
            .headers_mut()
            .insert(header::CONNECTION, HeaderValue::from_static("close"));
        return response;
    }
    next.run(request).await
}

/// Adds the browser-facing defensive headers to every response.
///
/// The policy is chosen from the response's content type rather than the
/// request path, so a file served from the web root cannot accidentally receive
/// the API policy or the other way round. The one request-dependent header is
/// HSTS, which is only truthful when this listener actually terminates TLS.
async fn security_headers(
    State(state): State<AppState>,
    request: Request<Body>,
    next: Next,
) -> Response {
    let mut response = next.run(request).await;
    harden_headers(response.headers_mut(), state.config.tls.is_some());
    response
}

/// Applies the defensive headers, given whether the listener is TLS.
///
/// Split from the middleware so the policy itself is a pure function with a
/// test, not a claim about a running server.
pub(crate) fn harden_headers(headers: &mut HeaderMap, tls: bool) {
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );

    // Only meaningful over TLS: sending it on a plaintext listener would tell
    // the browser to refuse the only address the venue has, and it would be a
    // claim the server cannot keep. `includeSubDomains` is deliberately absent:
    // the venue's certificate covers one host, and other names on the LAN are
    // not this listener's to pin.
    if tls {
        headers.insert(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000"),
        );
    }

    let is_document = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("text/html"));
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(if is_document { APP_CSP } else { API_CSP }),
    );

    // Static files set their own policy: hashed assets are immutable, the shell
    // is never cached. Everything else (the API, errors) is not cached at all.
    if !headers.contains_key(header::CACHE_CONTROL) {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
}

/// A request span that records the path and never the query string.
///
/// `TraceLayer`'s default span includes the full URI. Two kinds of secret travel
/// in a query string: the single-use WebSocket ticket, and the filters an
/// operator types (which can name a customer, a PC or a search term). Neither
/// belongs in a log line, and a ticket in a log is a ticket in a backup.
#[derive(Clone, Copy, Debug)]
struct RequestSpan;

impl<B> MakeSpan<B> for RequestSpan {
    fn make_span(&mut self, request: &Request<B>) -> tracing::Span {
        tracing::debug_span!(
            "request",
            method = %request.method(),
            path = %redacted_path(request.uri())
        )
    }
}

/// The part of a URI that is safe to log.
fn redacted_path(uri: &Uri) -> &str {
    uri.path()
}

/// Handler helper that confirms the state is reachable.
pub async fn state_ready(State(state): State<AppState>) -> impl IntoResponse {
    let ready = crate::db::ping(&state.db).await.is_ok();
    let status = if ready {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (status, Json(json!({ "ready": ready })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(content_type: Option<&str>) -> HeaderMap {
        let mut headers = HeaderMap::new();
        if let Some(value) = content_type {
            headers.insert(
                header::CONTENT_TYPE,
                HeaderValue::from_str(value).expect("value"),
            );
        }
        headers
    }

    #[test]
    fn an_api_response_gets_the_restrictive_policy() {
        let mut map = headers(Some("application/json"));
        harden_headers(&mut map, false);
        assert_eq!(map.get(header::CONTENT_SECURITY_POLICY).unwrap(), API_CSP);
        assert_eq!(map.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(), "nosniff");
        assert_eq!(map.get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
        assert_eq!(map.get(header::REFERRER_POLICY).unwrap(), "no-referrer");
        assert_eq!(map.get(header::CACHE_CONTROL).unwrap(), "no-store");
        assert!(
            map.get(header::STRICT_TRANSPORT_SECURITY).is_none(),
            "HSTS over a plaintext listener tells the browser to refuse the address it is talking to"
        );
    }

    #[test]
    fn the_dashboard_document_gets_the_policy_it_needs_to_boot() {
        let mut map = headers(Some("text/html; charset=utf-8"));
        harden_headers(&mut map, false);
        assert_eq!(map.get(header::CONTENT_SECURITY_POLICY).unwrap(), APP_CSP);
        assert!(APP_CSP.contains("script-src 'self'"));
        assert!(!APP_CSP.contains("unsafe-eval"));
    }

    #[test]
    fn hsts_is_sent_only_on_a_tls_listener() {
        let mut map = headers(Some("application/json"));
        harden_headers(&mut map, true);
        assert_eq!(
            map.get(header::STRICT_TRANSPORT_SECURITY).unwrap(),
            "max-age=31536000"
        );
    }

    #[test]
    fn a_handler_that_set_a_cache_policy_keeps_it() {
        let mut map = headers(Some("text/javascript"));
        map.insert(header::CACHE_CONTROL, HeaderValue::from_static("immutable"));
        harden_headers(&mut map, false);
        assert_eq!(map.get(header::CACHE_CONTROL).unwrap(), "immutable");
    }

    #[test]
    fn a_request_span_never_carries_the_query_string() {
        let uri: Uri = "/api/v1/ws?ticket=deadbeef&since=2026-12-15"
            .parse()
            .expect("uri");
        assert_eq!(redacted_path(&uri), "/api/v1/ws");
        assert!(!redacted_path(&uri).contains("ticket"));
    }
}
