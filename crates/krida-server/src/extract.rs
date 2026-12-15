//! Extractors that keep the error contract.

use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRequest, Request};
use serde::de::DeserializeOwned;
use tracing::debug;

use crate::error::ApiError;

/// A JSON body that fails with the standard [`ApiError`] shape.
///
/// Axum's built-in extractor answers a malformed body with a plain-text 422
/// that describes the Rust type it was trying to build. That is inconsistent
/// with every other failure and discloses internal type names, so every handler
/// takes this instead.
#[derive(Debug)]
pub struct JsonBody<T>(pub T);

impl<S, T> FromRequest<S> for JsonBody<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        match axum::Json::<T>::from_request(request, state).await {
            Ok(axum::Json(value)) => Ok(Self(value)),
            Err(rejection) => {
                let code = match &rejection {
                    JsonRejection::JsonDataError(_) | JsonRejection::JsonSyntaxError(_) => {
                        "malformed_payload"
                    }
                    JsonRejection::MissingJsonContentType(_) => "missing_content_type",
                    _ => "invalid_request",
                };
                // The body is not echoed and field values are never recorded,
                // but the deserializer's own complaint is logged. Without it a
                // rejected request leaves the client and the operator with the
                // same three words and no way to tell a bad field from a bad
                // encoding. The type name in that message never reaches the
                // response, which is the disclosure this extractor exists to
                // prevent.
                debug!(
                    code,
                    reason = %rejection.body_text(),
                    "request body rejected"
                );
                Err(ApiError::invalid(
                    code,
                    "The request body could not be read.",
                ))
            }
        }
    }
}

/// A query string that fails with the standard [`ApiError`] shape.
///
/// Axum's built-in extractor answers a malformed query with a plain-text 400
/// naming the Rust type it could not fill. A dashboard parsing JSON then sees a
/// parse failure instead of a message it can show, so every query-taking handler
/// uses this wrapper.
#[derive(Debug)]
pub struct QueryParams<T>(pub T);

impl<S, T> axum::extract::FromRequestParts<S> for QueryParams<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &S,
    ) -> Result<Self, Self::Rejection> {
        match axum::extract::Query::<T>::from_request_parts(parts, state).await {
            Ok(axum::extract::Query(value)) => Ok(Self(value)),
            Err(rejection) => {
                debug!(
                    reason = %rejection.body_text(),
                    "query string rejected"
                );
                Err(ApiError::invalid(
                    "invalid_query",
                    "The query string could not be read.",
                ))
            }
        }
    }
}

/// Extracts the client address supplied by the connection.
///
/// Wrapped rather than used directly because a router built without
/// `into_make_service_with_connect_info` has no such extension, and a test that
/// builds a router that way should get a clear failure instead of a panic. The
/// address is advisory: it is recorded for the audit log and never used to
/// authorise anything.
#[derive(Debug, Clone, Copy)]
pub struct ClientAddr(pub std::net::IpAddr);

impl<S> axum::extract::FromRequestParts<S> for ClientAddr
where
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _state: &S,
    ) -> Result<Self, Self::Rejection> {
        let addr = parts
            .extensions
            .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
            .map_or(
                std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
                |info| info.0.ip(),
            );
        Ok(Self(addr))
    }
}

#[cfg(test)]
mod tests {
    use axum::extract::FromRequestParts;

    use super::*;

    #[test]
    fn wrapper_is_transparent() {
        let body = JsonBody(7u32);
        assert_eq!(body.0, 7);
    }

    /// Round-trips a body through the extractor exactly as a handler would,
    /// so the rejection path is exercised rather than assumed.
    async fn decode(raw: &str, content_type: &str) -> Result<u32, ApiError> {
        let request = axum::http::Request::builder()
            .method("POST")
            .header(axum::http::header::CONTENT_TYPE, content_type)
            .body(axum::body::Body::from(raw.to_owned()))
            .expect("request");
        JsonBody::<u32>::from_request(request, &())
            .await
            .map(|body| body.0)
    }

    #[tokio::test]
    async fn a_decodable_body_passes_through() {
        assert_eq!(decode("7", "application/json").await.ok(), Some(7));
    }

    #[tokio::test]
    async fn a_broken_body_names_no_internal_type() {
        let Err(error) = decode("{\"wrong\": true}", "application/json").await else {
            panic!("a mismatched body must be rejected");
        };
        let message = format!("{error:?}");
        for leaked in ["u32", "JsonDataError", "serde", "expected"] {
            assert!(
                !message.contains(leaked),
                "response leaked {leaked:?}: {message}"
            );
        }
    }

    #[tokio::test]
    async fn a_missing_content_type_is_its_own_code() {
        let Err(error) = decode("7", "text/plain").await else {
            panic!("a missing content type must be rejected");
        };
        assert!(format!("{error:?}").contains("missing_content_type"));
    }

    #[derive(Debug, serde::Deserialize)]
    struct Limit {
        limit: i64,
    }

    async fn query(raw: &str) -> Result<i64, ApiError> {
        let request = axum::http::Request::builder()
            .uri(format!("/api/v1/pcs{raw}"))
            .body(())
            .expect("request");
        let (mut parts, ()) = request.into_parts();
        QueryParams::<Limit>::from_request_parts(&mut parts, &())
            .await
            .map(|params| params.0.limit)
    }

    #[tokio::test]
    async fn a_usable_query_string_passes_through() {
        assert_eq!(query("?limit=10").await.ok(), Some(10));
    }

    #[tokio::test]
    async fn a_broken_query_string_is_our_error_shape() {
        // `limit=ten` is not a number. Axum's own rejection is plain text that
        // names the expected type; the dashboard needs JSON it can display.
        let Err(error) = query("?limit=ten").await else {
            panic!("a non-numeric limit must be rejected");
        };
        let message = format!("{error:?}");
        assert!(message.contains("invalid_query"), "{message}");
        assert!(
            !message.contains("i64"),
            "response leaked a type: {message}"
        );
    }
}
