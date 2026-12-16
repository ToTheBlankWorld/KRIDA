//! Agent-facing endpoints.
//!
//! These are the only routes reachable without an operator session, so they are
//! written defensively: every field is validated, the credential is never echoed
//! back, and an event claiming to belong to another PC is refused.

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use krida_core::event::validate_batch;
use krida_core::protocol::{
    EventBatchRequest, EventBatchResponse, HeartbeatRequest, HeartbeatResponse, RegisterRequest,
    RegisterResponse,
};
use krida_core::timestamp;
use tracing::{info, warn};

use crate::auth::{AgentAuth, AgentCredential, digest_of, generate_secret};
use crate::error::{ApiError, ApiResult};
use crate::extract::JsonBody;
use crate::sessions;
use crate::state::AppState;
use crate::store::{self, Actor, AuditTarget};

/// Routes for this module.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/agent/register", post(register))
        .route("/agent/heartbeat", post(heartbeat))
        .route("/agent/events", post(ingest))
        .route("/agent/credential/rotate", post(rotate_credential))
}

async fn register(
    State(state): State<AppState>,
    JsonBody(body): JsonBody<RegisterRequest>,
) -> ApiResult<Json<RegisterResponse>> {
    body.validate()
        .map_err(|error| ApiError::invalid(error.code(), error.to_string()))?;

    let (credential, credential_digest) = generate_secret().map_err(ApiError::Internal)?;
    let token_digest = digest_of(body.enrollment_token.trim());

    let pc_id = store::enroll_pc(
        &state.db,
        &token_digest,
        body.machine_name.trim(),
        body.os_version.trim(),
        body.agent_version.trim(),
        &credential_digest,
    )
    .await
    .map_err(ApiError::Internal)?
    .ok_or_else(|| ApiError::Denied {
        code: "invalid_enrollment_token",
        message: "The enrolment token is unknown, expired or already used.".to_owned(),
    })?;

    info!(%pc_id, machine = %body.machine_name, "agent enrolled");

    store::record_audit(
        &state.db,
        Actor::Anonymous,
        "agent.enroll",
        Some(AuditTarget {
            kind: "pc",
            id: &pc_id.to_string(),
        }),
        &serde_json::json!({ "machine_name": body.machine_name }),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    Ok(Json(RegisterResponse {
        pc_id,
        credential,
        protocol_version: krida_core::meta::PROTOCOL_VERSION,
        heartbeat_interval_secs: state.config.heartbeat_interval_secs,
    }))
}

async fn heartbeat(
    State(state): State<AppState>,
    agent: AgentAuth,
    JsonBody(body): JsonBody<HeartbeatRequest>,
) -> ApiResult<Json<HeartbeatResponse>> {
    body.validate()
        .map_err(|error| ApiError::invalid(error.code(), error.to_string()))?;

    store::touch_pc(&state.db, agent.pc_id, body.agent_version.trim())
        .await
        .map_err(ApiError::Internal)?;

    // A sample is optional because an older agent does not send one. When it is
    // present it was validated with the rest of the heartbeat, so a stored row
    // cannot contain a CPU percentage outside `0..=100` or memory above the
    // installed total.
    if let Some(sample) = &body.health {
        store::insert_host_sample(&state.db, agent.pc_id, sample)
            .await
            .map_err(ApiError::Internal)?;
    }

    // The machine is told what the session on it is, so a screen at the desk can
    // show the customer's name and booked end. This is a display hint and
    // nothing else: no policy travels to the agent, and there is no field it
    // could act on even if one did (D-010).
    let session = sessions::notice(&state.db, agent.pc_id).await?;

    Ok(Json(HeartbeatResponse {
        server_time: timestamp::now(),
        next_heartbeat_secs: state.config.heartbeat_interval_secs,
        session,
    }))
}

async fn ingest(
    State(state): State<AppState>,
    agent: AgentAuth,
    JsonBody(body): JsonBody<EventBatchRequest>,
) -> ApiResult<Json<EventBatchResponse>> {
    if body.protocol_version != krida_core::meta::PROTOCOL_VERSION {
        return Err(ApiError::invalid(
            "unsupported_protocol",
            "The server does not accept this protocol version.",
        ));
    }

    validate_batch(&body.events)
        .map_err(|error| ApiError::invalid(error.code(), error.to_string()))?;

    // Every event is validated before anything is written, so a rejected batch
    // leaves no trace. A database failure part-way through the writes below is a
    // different case: the surviving rows are real, the response is a 500, and the
    // agent retries the whole batch — which is safe because each event carries its
    // own identifier and re-delivery is recognised as a duplicate.
    for event in &body.events {
        event
            .validate()
            .map_err(|error| ApiError::invalid(error.code(), error.to_string()))?;
    }

    // An agent may only write about itself. Without this check, a compromised
    // PC could inject events into another machine's history.
    if body.events.iter().any(|event| event.pc_id != agent.pc_id) {
        warn!(%agent.pc_id, "event batch contained a foreign pc_id");
        return Err(ApiError::Forbidden {
            permission: "agent:pc_scope",
        });
    }

    // A validated batch proves the agent is alive; liveness is written once per
    // batch rather than once per request.
    store::mark_seen(&state.db, agent.pc_id)
        .await
        .map_err(ApiError::Internal)?;

    let mut accepted = 0usize;
    let mut duplicates = 0usize;

    for event in &body.events {
        let device_id = match &event.device {
            Some(snapshot) => {
                let id = store::upsert_device(&state.db, agent.pc_id, snapshot)
                    .await
                    .map_err(ApiError::Internal)?;
                let present = event.kind != krida_core::event::EventKind::DeviceDisconnected;
                store::set_device_presence(&state.db, id, present)
                    .await
                    .map_err(ApiError::Internal)?;
                Some(id)
            }
            None => None,
        };

        let payload =
            serde_json::to_value(event).map_err(|error| ApiError::Internal(error.into()))?;
        let inserted = store::insert_event(&state.db, event, device_id, &payload)
            .await
            .map_err(ApiError::Internal)?;

        if inserted {
            accepted += 1;
            if let Err(error) = crate::alerts::on_event(&state, event, device_id).await {
                warn!(error = %error, "alert rule failed");
            }
        } else {
            duplicates += 1;
        }
    }

    Ok(Json(EventBatchResponse {
        accepted,
        duplicates,
        rejected: 0,
    }))
}

/// Replaces the caller's credential with a freshly generated one.
///
/// Rotation is authenticated with the credential it replaces, so an attacker
/// needs the current secret to obtain the next one. The new secret is returned
/// exactly once, in the response body, and is never stored in plaintext
/// anywhere on the server: like enrolment, this is a hand-off, not a lookup.
async fn rotate_credential(
    State(state): State<AppState>,
    agent: AgentCredential,
) -> ApiResult<Json<serde_json::Value>> {
    let (secret, digest) = generate_secret().map_err(ApiError::Internal)?;

    let rotated = store::rotate_credential(&state.db, agent.pc_id, &digest)
        .await
        .map_err(ApiError::Internal)?;

    if !rotated {
        // The PC was revoked between extraction and this statement. Reported as
        // unauthorised rather than as a conflict: from the agent's point of
        // view the credential it presented is no longer good for anything.
        warn!(pc_id = %agent.pc_id, "credential rotation refused: the PC is revoked");
        return Err(ApiError::Unauthorized);
    }

    info!(pc_id = %agent.pc_id, "agent rotated its credential");

    store::record_audit(
        &state.db,
        Actor::Agent(agent.pc_id),
        "agent.credential.rotate",
        Some(AuditTarget {
            kind: "pc",
            id: &agent.pc_id.to_string(),
        }),
        &serde_json::json!({}),
        None,
    )
    .await
    .map_err(ApiError::Internal)?;

    Ok(Json(serde_json::json!({ "credential": secret })))
}
