//! Serving the browser UI: the built app (`ui/dist`) embedded in the
//! binary, or a folder named by `SLOTPILOT_UI_DIR`, which wins (for
//! development, or to try another build without rebuilding the service).
//!
//! Release builds carry the files in the binary. Debug builds read them
//! from `ui/dist` of the source tree at run time, so `pnpm build` shows
//! without recompiling. A binary built before `pnpm build` has no UI and
//! says so on every page.
//!
//! The pages of race control have paths of their own (`/results`,
//! `/track-test`, …) that the app reads in the browser: any path whose
//! last part has no dot, outside `/api`, `/ws` and the handbook's `/docs`
//! (`docs.rs`), gets `index.html`.

use axum::Router;
use axum::extract::Request;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;
use tower::ServiceExt;
use tower_http::services::{ServeDir, ServeFile};

use crate::assets::{self, Source};

/// The built UI, as `pnpm build` left it in `ui/dist`. Missing is
/// allowed, so the service builds before the UI.
#[derive(RustEmbed)]
#[folder = "../../ui/dist"]
#[allow_missing = true]
pub struct BuiltUi;

/// How to build the UI, for the start-up message.
pub const BUILD: &str = "pnpm --dir ui build";

/// The answer to every page when there is no UI.
pub const MISSING_TEXT: &str = "\
This SlotPilot service was built without its browser UI.
Build the UI with `pnpm --dir ui build` and then the service again,
or point SLOTPILOT_UI_DIR at a folder with a built UI.
";

/// Whether `path` is a page of the app rather than a file: its last part
/// has no dot, and it lies outside the API, the live connection and the
/// handbook.
fn is_page(path: &str) -> bool {
    let path = path.trim_start_matches('/');
    let first = path.split('/').next().unwrap_or_default();
    let last = path.rsplit('/').next().unwrap_or_default();
    first != "api" && first != "ws" && first != "docs" && !last.contains('.')
}

/// The router serving the UI from `source`, with the files of `E` as the
/// embedded ones.
/// Paths under `/api/` are no part of it: the API has no such endpoint.
pub fn router<E: RustEmbed + Send + Sync + 'static>(source: Source) -> Router {
    let ui = match source {
        Source::Dir(dir) => {
            let index = ServeFile::new(dir.join("index.html"));
            let files = ServeDir::new(dir);
            Router::new().fallback(move |request: Request| async move {
                if is_page(request.uri().path()) {
                    index.oneshot(request).await.into_response()
                } else {
                    files.oneshot(request).await.into_response()
                }
            })
        }
        Source::Embedded => Router::new().fallback(embedded::<E>),
        Source::Missing => Router::new().fallback(|| async { assets::missing(MISSING_TEXT) }),
    };
    ui.layer(middleware::from_fn(no_api))
}

/// Answers a path under `/api/` that no route took: no such endpoint.
async fn no_api(request: Request, next: Next) -> Response {
    let path = request.uri().path();
    if path == "/api" || path.starts_with("/api/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    next.run(request).await
}

/// Serves a file of `E`: `index.html` for a page of the app, 404 for anything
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
    let path = if is_page(uri.path()) {
        "index.html"
    } else {
        uri.path().trim_start_matches('/')
    };
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    assets::embedded_file::<E>(path, &headers, cache)
        .unwrap_or_else(|| StatusCode::NOT_FOUND.into_response())
}

#[cfg(test)]
mod tests {
    use axum::body::Body;

    use axum::http::header;

    use super::*;
    use crate::test_support;

    /// A tiny built UI for the tests.
    #[derive(RustEmbed)]
    #[folder = "test-ui"]
    struct TestUi;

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
        let body = test_support::body_bytes(response.into_body())
            .await
            .to_vec();
        Reply {
            status,
            headers,
            body,
        }
    }

    #[tokio::test]
    async fn the_embedded_ui_serves_its_files_with_their_types() {
        let router = router::<TestUi>(Source::Embedded);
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

    #[test]
    fn pages_are_paths_without_a_dot_outside_the_api() {
        assert!(is_page("/"));
        assert!(is_page("/results"));
        assert!(is_page("/track-test/"));
        assert!(is_page("/log"));
        assert!(!is_page("/index.html"));
        assert!(!is_page("/assets/app-1a2b.js"));
        assert!(!is_page("/api"));
        assert!(!is_page("/api/nothing"));
        assert!(!is_page("/ws"));
        assert!(!is_page("/docs"));
        assert!(!is_page("/docs/"));
        assert!(!is_page("/docs/operations/network"));
    }

    #[tokio::test]
    async fn the_pages_of_the_app_get_its_index_page() {
        let router = router::<TestUi>(Source::Embedded);
        for path in [
            "/results",
            "/track-test",
            "/log?result=3",
            "/view",
            "/view/slotpilot-tv?lanes=1,3",
            // An old link, by the view's name before its id; the page
            // shows the id in the address bar.
            "/view/tv?lanes=1,3",
            "/view/tv/",
            "/preset/tv-wohnzimmer",
        ] {
            let reply = get(router.clone(), path, &[]).await;
            assert_eq!(reply.status, StatusCode::OK, "{path}");
            assert!(
                String::from_utf8(reply.body)
                    .unwrap()
                    .contains("<title>test")
            );
        }
        let reply = get(router, "/api/nothing", &[]).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn an_unchanged_embedded_file_is_not_sent_again() {
        let router = router::<TestUi>(Source::Embedded);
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
        std::fs::create_dir(dir.path().join("assets")).unwrap();
        std::fs::write(dir.path().join("assets/app.js"), "app").unwrap();
        let router = router::<TestUi>(Source::Dir(dir.path().into()));
        let reply = get(router.clone(), "/", &[]).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.body, b"<title>from disk");
        let reply = get(router.clone(), "/connector-test", &[]).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.body, b"<title>from disk");
        let reply = get(router.clone(), "/assets/app.js", &[]).await;
        assert_eq!(reply.body, b"app");
        let reply = get(router.clone(), "/assets/missing.js", &[]).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        let reply = get(router, "/api/nothing", &[]).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn without_a_ui_every_page_says_how_to_get_one() {
        let router = router::<TestUi>(Source::Missing);
        let reply = get(router, "/", &[]).await;
        assert_eq!(reply.status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(reply.body, MISSING_TEXT.as_bytes());
    }
}
