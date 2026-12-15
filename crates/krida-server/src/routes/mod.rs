//! HTTP surface.

pub mod account;
pub mod admin;
pub mod agent;
pub mod alerts;
pub mod assets;
pub mod events;
pub mod fleet;
pub mod history;
pub mod live;
pub mod sessions;
pub mod settings;
pub mod web;

use std::time::Duration;

use axum::extract::State;
use axum::http::{HeaderValue, Request, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use krida_core::meta::{PRODUCT_NAME, VERSION};
use krida_core::protocol::ApiError as ApiErrorBody;
use serde_json::json;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::TraceLayer;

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
        .layer(middleware::from_fn(security_headers))
        .layer(TraceLayer::new_for_http())
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            REQUEST_TIMEOUT,
        ))
        .layer(RequestBodyLimitLayer::new(MAX_BODY_BYTES))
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

/// Adds the browser-facing defensive headers to every response.
///
/// API responses carry the most restrictive policy that works. The dashboard
/// document is the one exception: it has to load its own bundle. The policy is
/// chosen from the response's content type rather than the request path, so a
/// file served from the web root cannot accidentally receive the API policy or
/// the other way round.
async fn security_headers(request: Request<axum::body::Body>, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );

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
    response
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
