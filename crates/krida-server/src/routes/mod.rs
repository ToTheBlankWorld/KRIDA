//! HTTP surface.

pub mod account;
pub mod admin;
pub mod agent;
pub mod alerts;
pub mod events;
pub mod fleet;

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
        .merge(alerts::router())
        .merge(events::router())
        .merge(admin::router());

    Router::new()
        .route("/healthz", get(health))
        .nest("/api/v1", api)
        .fallback(not_found)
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

async fn not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(ApiErrorBody {
            code: "not_found".to_owned(),
            message: "No such endpoint.".to_owned(),
        }),
    )
        .into_response()
}

/// Adds the browser-facing defensive headers to every response.
///
/// The API never renders HTML, so the policy is the most restrictive one that
/// works: nothing may be loaded at all. That turns a would-be stored-XSS into a
/// blank page even if a value ever escaped its escape.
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
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; frame-ancestors 'none'; base-uri 'none'"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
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
