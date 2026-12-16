//! The dashboard's live channel: ticket issue and the WebSocket itself.

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{FromRequestParts, Query, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use krida_core::ids::UserId;
use krida_core::timestamp;
use serde::Deserialize;
use serde_json::json;
use tokio::sync::broadcast::error::RecvError;
use tracing::{debug, warn};

use crate::auth::AuthUser;
use crate::error::{ApiError, ApiResult};
use crate::live::{LiveEvent, TicketError};
use crate::state::AppState;

/// Routes for this module.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/ws-ticket", post(issue_ticket))
        .route("/ws", get(socket))
}

/// Returns a single-use ticket the browser presents at the WebSocket handshake.
async fn issue_ticket(
    State(state): State<AppState>,
    user: AuthUser,
) -> ApiResult<Json<serde_json::Value>> {
    let (ticket, expires_in) = state
        .live
        .issue_ticket(user.id)
        .map_err(|error| match error {
            TicketError::Capacity => ApiError::ServiceUnavailable {
                code: "live_ticket_capacity",
                message: "Too many unredeemed dashboard tickets.".to_owned(),
            },
            other => ApiError::Internal(other.into()),
        })?;
    Ok(Json(json!({
        "ticket": ticket,
        "expires_in_secs": expires_in,
    })))
}

/// What a handshake may present.
#[derive(Debug, Deserialize)]
struct SocketQuery {
    ticket: Option<String>,
}

/// Upgrades a ticketed request to a WebSocket.
///
/// The ticket is redeemed before the upgrade is even parsed, so a caller without
/// one is answered `401` whether or not its request looks like a handshake. The
/// upgrade is therefore extracted by hand rather than by argument: an extractor
/// would run first and answer `400` to a plain `GET`, which is true about the
/// request's shape but misleading about why it was refused.
async fn socket(
    State(state): State<AppState>,
    Query(query): Query<SocketQuery>,
    request: Request,
) -> Response {
    let Some(presented) = query.ticket.as_deref() else {
        warn!("live socket refused: no ticket presented");
        return ApiError::Unauthorized.into_response();
    };
    // A dashboard cookie is deliberately not accepted here. The cookie is
    // presented to every request the page makes; a socket lives outside the
    // request/response cycle and would otherwise stay open after the session
    // that opened it ended. The ticket is short-lived, single-use and unknown to
    // anyone who did not just ask for it.
    let Some(user_id) = state.live.redeem(presented) else {
        warn!("live socket refused: unknown, used or expired ticket");
        return ApiError::Unauthorized.into_response();
    };

    let (mut parts, _body) = request.into_parts();
    let upgrade = match WebSocketUpgrade::from_request_parts(&mut parts, &state).await {
        Ok(upgrade) => upgrade,
        Err(rejection) => {
            warn!("live socket refused: not a websocket handshake");
            return rejection.into_response();
        }
    };

    let Some(guard) = state.live.connect() else {
        warn!("live socket refused: connection limit reached");
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({
                "code": "live_at_capacity",
                "message": "Too many dashboard connections are open.",
            })),
        )
            .into_response();
    };

    let connection_state = state.clone();
    upgrade.on_upgrade(move |socket| session(socket, connection_state, user_id, guard))
}

/// One socket's lifetime.
///
/// Two sources are polled together: the broadcast channel (server push) and the
/// socket itself (close frames, and pings that the transport answers). The
/// client is not expected to send application messages, so anything it does send
/// is ignored rather than acted on.
async fn session(
    mut socket: WebSocket,
    state: AppState,
    user_id: UserId,
    _guard: crate::live::ConnectionGuard,
) {
    let mut receiver = state.live.subscribe();

    let hello = json!({
        "type": "hello",
        "user_id": user_id,
        "server_time": timestamp::format(timestamp::now()),
        "protocol_version": krida_core::meta::PROTOCOL_VERSION,
    });
    if send(&mut socket, &hello).await.is_err() {
        return;
    }

    loop {
        tokio::select! {
            pushed = receiver.recv() => match pushed {
                Ok(event) => {
                    if send_serialised(&mut socket, &event).await.is_err() {
                        break;
                    }
                }
                Err(RecvError::Lagged(skipped)) => {
                    // The gap is unknowable from here. Asking the client to
                    // refetch is the only response that cannot show stale data.
                    debug!(skipped, "live subscriber lagged; asking for a resync");
                    let event = LiveEvent::Resync { reason: "lagged" };
                    if send_serialised(&mut socket, &event).await.is_err() {
                        break;
                    }
                }
                Err(RecvError::Closed) => break,
            },
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Close(_))) | None => break,
                Some(Ok(_)) => {}
                Some(Err(error)) => {
                    debug!(error = %error, "live socket read failed");
                    break;
                }
            },
        }
    }

    let _ = socket.send(Message::Close(None)).await;
    debug!(%user_id, "live socket closed");
}

async fn send(socket: &mut WebSocket, value: &serde_json::Value) -> Result<(), ()> {
    socket
        .send(Message::Text(value.to_string().into()))
        .await
        .map_err(|_| ())
}

async fn send_serialised(socket: &mut WebSocket, event: &LiveEvent) -> Result<(), ()> {
    let text = serde_json::to_string(event).map_err(|error| {
        // This cannot happen for these types, but a serialisation failure must
        // close the socket rather than silently skip an event.
        warn!(error = %error, "live event could not be serialised");
    })?;
    socket
        .send(Message::Text(text.into()))
        .await
        .map_err(|_| ())
}
