//! HTTP error mapping.
//!
//! Handlers return [`ApiError`]; this module turns it into a response with a
//! stable code and an HTTP status. Internal detail is logged, never returned:
//! a database error message can disclose schema, credentials or file paths.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use krida_core::protocol::ApiError as ApiErrorBody;
use serde_json::json;
use tracing::error;

/// Everything a handler can fail with.
#[derive(Debug)]
pub enum ApiError {
    /// No valid session or credential was presented.
    Unauthorized,
    /// The agent credential authenticated, but is older than the configured
    /// maximum age and must be rotated before normal calls are accepted.
    CredentialExpired,
    /// A credential was presented but rejected, with a specific reason.
    Denied {
        /// Stable code, for example `invalid_enrollment_token`.
        code: &'static str,
        /// Safe message.
        message: String,
    },
    /// A session exists but the role does not permit the action.
    Forbidden {
        /// Permission that was required.
        permission: &'static str,
    },
    /// The object does not exist, or the caller may not know that it does.
    NotFound,
    /// The request was well-formed JSON but semantically invalid.
    Invalid {
        /// Stable code.
        code: &'static str,
        /// Safe message.
        message: String,
    },
    /// The request conflicts with current state.
    Conflict {
        /// Stable code.
        code: &'static str,
        /// Safe message.
        message: String,
    },
    /// A bounded in-process resource is at capacity; retry once it drains.
    ServiceUnavailable {
        /// Stable code.
        code: &'static str,
        /// Safe message.
        message: String,
    },
    /// Something failed that the caller cannot fix.
    Internal(anyhow::Error),
}

impl ApiError {
    /// Builds an [`ApiError::Invalid`].
    pub fn invalid(code: &'static str, message: impl Into<String>) -> Self {
        Self::Invalid {
            code,
            message: message.into(),
        }
    }

    /// Builds an [`ApiError::Conflict`].
    pub fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self::Conflict {
            code,
            message: message.into(),
        }
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        Self::Internal(error.into())
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(error: anyhow::Error) -> Self {
        Self::Internal(error)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, body) = match self {
            Self::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                ApiErrorBody {
                    code: "unauthorized".to_owned(),
                    message: "Authentication required.".to_owned(),
                },
            ),
            Self::CredentialExpired => (
                StatusCode::UNAUTHORIZED,
                ApiErrorBody {
                    code: "credential_expired".to_owned(),
                    message: "The agent credential has expired and must be rotated.".to_owned(),
                },
            ),
            Self::Denied { code, message } => (
                StatusCode::UNAUTHORIZED,
                ApiErrorBody {
                    code: code.to_owned(),
                    message,
                },
            ),
            Self::Forbidden { permission } => (
                StatusCode::FORBIDDEN,
                ApiErrorBody {
                    code: "permission_denied".to_owned(),
                    message: format!("This action requires the {permission} permission."),
                },
            ),
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                ApiErrorBody {
                    code: "not_found".to_owned(),
                    message: "The requested object does not exist.".to_owned(),
                },
            ),
            Self::Invalid { code, message } => (
                StatusCode::BAD_REQUEST,
                ApiErrorBody {
                    code: code.to_owned(),
                    message,
                },
            ),
            Self::Conflict { code, message } => (
                StatusCode::CONFLICT,
                ApiErrorBody {
                    code: code.to_owned(),
                    message,
                },
            ),
            Self::ServiceUnavailable { code, message } => (
                StatusCode::SERVICE_UNAVAILABLE,
                ApiErrorBody {
                    code: code.to_owned(),
                    message,
                },
            ),
            Self::Internal(error) => {
                // The detail is for operators reading logs, not for the client.
                error!(error = %error, "request failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ApiErrorBody {
                        code: "internal_error".to_owned(),
                        message: "The server could not complete the request.".to_owned(),
                    },
                )
            }
        };

        (status, Json(body)).into_response()
    }
}

/// Convenience alias used by handlers.
pub type ApiResult<T> = Result<T, ApiError>;

/// Returns a JSON acknowledgement body.
pub fn ok_body() -> Json<serde_json::Value> {
    Json(json!({ "status": "ok" }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;

    async fn render(error: ApiError) -> (StatusCode, String) {
        let response = error.into_response();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 8192).await.expect("body");
        (status, String::from_utf8(bytes.to_vec()).expect("utf8"))
    }

    #[tokio::test]
    async fn unauthorised_maps_to_401() {
        let (status, body) = render(ApiError::Unauthorized).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert!(body.contains("unauthorized"));
    }

    #[tokio::test]
    async fn an_expired_agent_credential_maps_to_a_distinct_401_code() {
        let (status, body) = render(ApiError::CredentialExpired).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert!(body.contains("credential_expired"), "{body}");
        assert!(!body.contains("unauthorized"), "{body}");
    }

    #[tokio::test]
    async fn forbidden_maps_to_403_with_the_missing_permission() {
        let (status, body) = render(ApiError::Forbidden {
            permission: "manage_users",
        })
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert!(body.contains("manage_users"));
    }

    #[tokio::test]
    async fn capacity_maps_to_503_with_a_stable_code() {
        let (status, body) = render(ApiError::ServiceUnavailable {
            code: "live_ticket_capacity",
            message: "Too many unredeemed dashboard tickets.".to_owned(),
        })
        .await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert!(body.contains("live_ticket_capacity"), "{body}");
    }

    #[tokio::test]
    async fn internal_errors_do_not_leak_detail() {
        let secret = "connection refused: password=krida_dev_only";
        let (status, body) = render(ApiError::Internal(anyhow::anyhow!(secret))).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(!body.contains("krida_dev_only"));
        assert!(!body.contains("password"));
    }
}
