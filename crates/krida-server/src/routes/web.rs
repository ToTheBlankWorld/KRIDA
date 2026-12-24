//! Serves the built dashboard from the same origin as the API.
//!
//! One origin removes CORS from the production deployment entirely, and it means
//! the session cookie is never sent to a host the operator did not load. The
//! handler is a small static server rather than a directory-serving layer because
//! the three behaviours that matter are specific:
//!
//! - an unknown path that looks like a page returns `index.html`, so a client
//!   route survives a reload;
//! - an unknown path that looks like a file returns `404`, because returning HTML
//!   for a missing `.js` makes the browser parse a page as JavaScript;
//! - hashed assets are immutable for a year while `index.html` is never cached,
//!   so a deploy is picked up on the next navigation without a hard refresh;
//! - marked text assets are served gzip-compressed when the client accepts it,
//!   while API responses stay uncompressed and unchanged.

use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::extract::State;
use axum::http::{Extensions, HeaderMap, Method, StatusCode, Uri, Version, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;

use crate::state::AppState;

/// Smallest dashboard asset worth compressing, in bytes.
///
/// Below this a gzip header and trailer cost more than the saved bytes. The
/// value is shared with the router's [`tower_http::compression::predicate::SizeAbove`]
/// predicate so the policy lives in one place.
pub const MIN_COMPRESS_BYTES: u16 = 256;

/// Marks a response produced by [`asset_response`] as a compressible dashboard
/// asset.
///
/// The compression predicate keys on this marker rather than on the content
/// type alone, so an API JSON response can never be compressed by accident even
/// though it shares `application/json` with a source map.
#[derive(Clone, Copy, Debug)]
pub struct CompressibleAsset;

/// Compression predicate for dashboard assets.
///
/// Only responses marked with [`CompressibleAsset`] and carrying a text-based
/// (or JSON/SVG) media type are compressed. Images and fonts are already
/// compressed, and API responses are deliberately excluded so their contract
/// and framing stay unchanged.
pub(crate) fn should_compress(
    _status: StatusCode,
    _version: Version,
    headers: &HeaderMap,
    extensions: &Extensions,
) -> bool {
    extensions.get::<CompressibleAsset>().is_some()
        && headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(is_compressible_type)
}

/// Whether a media type benefits from gzip.
fn is_compressible_type(content_type: &str) -> bool {
    let media_type = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    media_type.starts_with("text/")
        || matches!(
            media_type.as_str(),
            "application/json" | "application/manifest+json" | "image/svg+xml"
        )
}

/// The file served for `/` and for client-side routes.
const INDEX: &str = "index.html";

/// Cache policy for hashed build output.
const IMMUTABLE: &str = "public, max-age=31536000, immutable";
/// Cache policy for unhashed root files such as the favicon.
const SHORT: &str = "public, max-age=300";
/// Cache policy for the application shell.
const REVALIDATE: &str = "no-store";

/// Serves a dashboard file or the application shell.
pub async fn spa(
    State(state): State<AppState>,
    method: Method,
    uri: Uri,
    _headers: HeaderMap,
) -> Response {
    let path = uri.path();

    // The API keeps its JSON error contract even when the path is unknown.
    if path == "/api" || path.starts_with("/api/") {
        return super::not_found().await;
    }

    if method != Method::GET && method != Method::HEAD {
        return (
            StatusCode::METHOD_NOT_ALLOWED,
            [(header::ALLOW, "GET, HEAD")],
            axum::Json(json!({
                "code": "method_not_allowed",
                "message": "The dashboard is read over GET.",
            })),
        )
            .into_response();
    }

    let Some(relative) = safe_relative(path) else {
        return not_found_json();
    };

    let file = state.config.web_dir.join(&relative);
    match tokio::fs::read(&file).await {
        Ok(bytes) => {
            let cache = cache_policy(&relative);
            asset_response(&relative, bytes, cache, method == Method::HEAD)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // A missing asset is a broken deploy, not a client route. Answering
            // with HTML here would make the browser execute the shell as a
            // module and fail with a MIME error that hides the real cause.
            if relative.extension().is_some() {
                return not_found_json();
            }
            serve_index(&state, method == Method::HEAD).await
        }
        Err(error) => {
            tracing::error!(path = %relative.display(), error = %error, "dashboard asset unreadable");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                axum::Json(json!({
                    "code": "asset_unreadable",
                    "message": "The dashboard could not be read from disk.",
                })),
            )
                .into_response()
        }
    }
}

async fn serve_index(state: &AppState, head: bool) -> Response {
    match tokio::fs::read(state.config.web_dir.join(INDEX)).await {
        Ok(bytes) => asset_response(Path::new(INDEX), bytes, REVALIDATE, head),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            axum::Json(json!({
                "code": "dashboard_not_built",
                "message": "The dashboard has not been built. Run `pnpm build` in web/.",
            })),
        )
            .into_response(),
    }
}

/// Converts a request path into a path below the web root, or `None`.
///
/// Only characters that appear in the dashboard bundler's output are accepted.
/// Rejecting everything else is simpler to reason about than trying to enumerate
/// the ways a path can escape a directory, and no legitimate asset needs a space
/// or a percent-encoded separator in its name.
fn safe_relative(path: &str) -> Option<PathBuf> {
    // Exactly one leading slash is removed: a second one is an empty segment,
    // and accepting it would make `//etc/passwd` mean the same path as
    // `/etc/passwd` to a reader even though it cannot escape the web root.
    let trimmed = path.strip_prefix('/').unwrap_or(path);
    if trimmed.is_empty() {
        return Some(PathBuf::from(INDEX));
    }
    let mut out = PathBuf::new();
    for segment in trimmed.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return None;
        }
        if !segment.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_')
        }) {
            return None;
        }
        out.push(segment);
    }
    Some(out)
}

fn cache_policy(relative: &Path) -> &'static str {
    if relative == Path::new(INDEX) {
        return REVALIDATE;
    }
    let first = relative
        .components()
        .next()
        .and_then(|component| component.as_os_str().to_str());
    if first == Some("assets") {
        IMMUTABLE
    } else {
        SHORT
    }
}

fn content_type(relative: &Path) -> &'static str {
    match relative
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "txt" => "text/plain; charset=utf-8",
        "webmanifest" => "application/manifest+json",
        _ => "application/octet-stream",
    }
}

fn asset_response(relative: &Path, bytes: Vec<u8>, cache: &'static str, head: bool) -> Response {
    let body = if head {
        Body::empty()
    } else {
        Body::from(bytes)
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type(relative))
        .header(header::CACHE_CONTROL, cache)
        .extension(CompressibleAsset)
        .body(body)
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn not_found_json() -> Response {
    (
        StatusCode::NOT_FOUND,
        axum::Json(json!({
            "code": "not_found",
            "message": "No such file.",
        })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn the_root_is_the_application_shell() {
        assert_eq!(safe_relative("/"), Some(PathBuf::from(INDEX)));
    }

    #[test]
    fn traversal_is_refused_in_every_form() {
        for path in [
            "/../secrets",
            "/assets/../../etc/passwd",
            "/assets/%2e%2e/secret",
            "//etc/passwd",
            "/a//b",
            "/a/./b",
            "/a\\b",
        ] {
            assert_eq!(safe_relative(path), None, "{path} must be refused");
        }
    }

    #[test]
    fn a_built_asset_is_accepted() {
        assert_eq!(
            safe_relative("/assets/index-D3adb33f.js"),
            Some(PathBuf::from("assets").join("index-D3adb33f.js"))
        );
    }

    #[test]
    fn hashed_assets_are_immutable_and_the_shell_is_not() {
        assert_eq!(cache_policy(Path::new(INDEX)), REVALIDATE);
        assert_eq!(cache_policy(Path::new("assets/app.js")), IMMUTABLE);
        assert_eq!(cache_policy(Path::new("favicon.svg")), SHORT);
    }

    #[test]
    fn the_content_type_is_never_sniffed_from_the_name_alone() {
        assert_eq!(
            content_type(Path::new("app.js")),
            "text/javascript; charset=utf-8"
        );
        assert_eq!(
            content_type(Path::new("index.html")),
            "text/html; charset=utf-8"
        );
        assert_eq!(
            content_type(Path::new("blob.bin")),
            "application/octet-stream"
        );
    }

    fn predicate_result(content_type: &str, marked: bool) -> bool {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_str(content_type).expect("content type"),
        );
        let mut extensions = Extensions::new();
        if marked {
            extensions.insert(CompressibleAsset);
        }
        should_compress(StatusCode::OK, Version::HTTP_11, &headers, &extensions)
    }

    #[test]
    fn only_marked_compressible_assets_are_compressed() {
        assert!(predicate_result("text/javascript; charset=utf-8", true));
        assert!(predicate_result("text/css; charset=utf-8", true));
        assert!(predicate_result("text/html; charset=utf-8", true));
        assert!(predicate_result("application/json; charset=utf-8", true));
        assert!(predicate_result("image/svg+xml", true));
        assert!(
            !predicate_result("text/javascript; charset=utf-8", false),
            "an unmarked JSON or script response is not a dashboard asset"
        );
        assert!(
            !predicate_result("application/json; charset=utf-8", false),
            "API JSON must keep its unencoded contract"
        );
        assert!(!predicate_result("font/woff2", true));
        assert!(!predicate_result("image/png", true));
    }
}
