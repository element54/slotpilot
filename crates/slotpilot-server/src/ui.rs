//! Serving the browser UI: the built app (`ui/dist`) embedded in the
//! binary, or a folder named by `SLOTPILOT_UI_DIR`, which wins (for
//! development, or to try another build without rebuilding the service).
//!
//! Release builds carry the files in the binary. Debug builds read them
//! from `ui/dist` of the source tree at run time, so `pnpm build` shows
//! without recompiling. A binary built before `pnpm build` has no UI and
//! says so on every page.

use std::path::PathBuf;

use axum::Router;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;
use tower_http::services::ServeDir;

/// The built UI, as `pnpm build` left it in `ui/dist`. Missing is
/// allowed, so the service builds before the UI.
#[derive(RustEmbed)]
#[folder = "../../ui/dist"]
#[allow_missing = true]
pub struct BuiltUi;

/// Where the UI comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiSource {
    /// A folder on disk.
    Dir(PathBuf),
    /// The files built into the binary.
    Embedded,
    /// Neither: pages explain how to get a UI.
    Missing,
}

/// The answer to every page when there is no UI.
pub const MISSING_TEXT: &str = "\
This SlotPilot service was built without its browser UI.
Build the UI with `pnpm --dir ui build` and then the service again,
or point SLOTPILOT_UI_DIR at a folder with a built UI.
";

/// Chooses the UI: the folder `override_dir` (`SLOTPILOT_UI_DIR`) if
/// set, else the embedded files if they hold an app.
pub fn choose(override_dir: Option<PathBuf>, embedded: bool) -> UiSource {
    match override_dir {
        Some(dir) => UiSource::Dir(dir),
        None if embedded => UiSource::Embedded,
        None => UiSource::Missing,
    }
}

/// Whether `E` holds an app, i.e. an `index.html`.
pub fn has_app<E: RustEmbed>() -> bool {
    E::get("index.html").is_some()
}

impl UiSource {
    /// Where the UI comes from, for the start-up message.
    pub fn describe(&self) -> String {
        match self {
            UiSource::Dir(dir) => format!("folder {}", dir.display()),
            UiSource::Embedded => "built in".to_owned(),
            UiSource::Missing => "none (build it with `pnpm --dir ui build`)".to_owned(),
        }
    }

    /// The router serving the UI from this source, with the files of `E`
    /// as the embedded ones.
    pub fn router<E: RustEmbed + Send + Sync + 'static>(self) -> Router {
        match self {
            UiSource::Dir(dir) => Router::new().fallback_service(ServeDir::new(dir)),
            UiSource::Embedded => Router::new().fallback(embedded::<E>),
            UiSource::Missing => Router::new().fallback(missing),
        }
    }
}

async fn missing() -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/plain; charset=utf-8"),
        )],
        MISSING_TEXT,
    )
        .into_response()
}

/// Serves a file of `E`: `index.html` for a folder, 404 for anything
/// else that is not there. Files under `assets/` carry a content hash in
/// their names (Vite), so browsers may keep them; everything else is
/// checked again each time by its ETag.
async fn embedded<E: RustEmbed + Send + Sync + 'static>(
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let mut path = uri.path().trim_start_matches('/').to_owned();
    if path.is_empty() || path.ends_with('/') {
        path.push_str("index.html");
    }
    let Some(file) = E::get(&path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let etag = format!(
        "\"{}\"",
        file.metadata
            .sha256_hash()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    );
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let mut response = if headers
        .get(header::IF_NONE_MATCH)
        .is_some_and(|value| value.as_bytes() == etag.as_bytes())
    {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        let mut response = file.data.into_owned().into_response();
        if let Ok(value) = HeaderValue::from_str(file.metadata.mimetype()) {
            response.headers_mut().insert(header::CONTENT_TYPE, value);
        }
        response
    };
    let response_headers = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(&etag) {
        response_headers.insert(header::ETAG, value);
    }
    response_headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    response
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::extract::Request;
    use tower::ServiceExt;

    use super::*;

    /// A tiny built UI for the tests.
    #[derive(RustEmbed)]
    #[folder = "test-ui"]
    struct TestUi;

    #[derive(RustEmbed)]
    #[folder = "test-ui-missing"]
    #[allow_missing = true]
    struct NoUi;

    struct Reply {
        status: StatusCode,
        headers: HeaderMap,
        body: Vec<u8>,
    }

    async fn get(router: Router, path: &str, headers: &[(&str, &str)]) -> Reply {
        let mut request = Request::get(path);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = router
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec();
        Reply {
            status,
            headers,
            body,
        }
    }

    #[test]
    fn the_folder_override_wins_over_the_embedded_ui() {
        assert_eq!(
            choose(Some("my/ui".into()), true),
            UiSource::Dir("my/ui".into())
        );
        assert_eq!(
            choose(Some("my/ui".into()), false),
            UiSource::Dir("my/ui".into())
        );
        assert_eq!(choose(None, true), UiSource::Embedded);
        assert_eq!(choose(None, false), UiSource::Missing);
    }

    #[test]
    fn an_embedded_ui_needs_an_index_page() {
        assert!(has_app::<TestUi>());
        assert!(!has_app::<NoUi>());
    }

    #[tokio::test]
    async fn the_embedded_ui_serves_its_files_with_their_types() {
        let router = UiSource::Embedded.router::<TestUi>();
        let reply = get(router.clone(), "/", &[]).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.headers[header::CONTENT_TYPE], "text/html");
        assert_eq!(reply.headers[header::CACHE_CONTROL], "no-cache");
        assert!(
            String::from_utf8(reply.body)
                .unwrap()
                .contains("<title>test")
        );

        let reply = get(router.clone(), "/index.html?view=tv", &[]).await;
        assert_eq!(reply.status, StatusCode::OK);

        let reply = get(router.clone(), "/assets/app-1a2b.js", &[]).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.headers[header::CONTENT_TYPE], "text/javascript");
        assert_eq!(
            reply.headers[header::CACHE_CONTROL],
            "public, max-age=31536000, immutable"
        );
        assert_eq!(reply.body, b"console.log(\"app\")\n");

        let reply = get(router, "/assets/missing.js", &[]).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn an_unchanged_embedded_file_is_not_sent_again() {
        let router = UiSource::Embedded.router::<TestUi>();
        let reply = get(router.clone(), "/", &[]).await;
        let etag = reply.headers[header::ETAG].to_str().unwrap().to_owned();
        let reply = get(router.clone(), "/", &[("if-none-match", &etag)]).await;
        assert_eq!(reply.status, StatusCode::NOT_MODIFIED);
        assert!(reply.body.is_empty());
        let reply = get(router, "/", &[("if-none-match", "\"other\"")]).await;
        assert_eq!(reply.status, StatusCode::OK);
    }

    #[tokio::test]
    async fn a_folder_is_served_from_disk() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), "<title>from disk").unwrap();
        let router = UiSource::Dir(dir.path().into()).router::<TestUi>();
        let reply = get(router, "/", &[]).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.body, b"<title>from disk");
    }

    #[tokio::test]
    async fn without_a_ui_every_page_says_how_to_get_one() {
        let router = UiSource::Missing.router::<TestUi>();
        let reply = get(router, "/", &[]).await;
        assert_eq!(reply.status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(reply.body, MISSING_TEXT.as_bytes());
    }
}
