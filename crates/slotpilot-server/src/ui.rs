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
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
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
    ui.layer(middleware::from_fn(with_policy))
        .layer(middleware::from_fn(type_files_as_text))
        .layer(middleware::from_fn(no_api))
}

/// The content security policy of the app's pages up to its `connect-src`:
/// everything comes from the service itself, the files of packages and
/// the modules of plugins included, which it serves from their packages.
///
/// - `'wasm-unsafe-eval'`: the HEIC decoder compiles its WebAssembly.
/// - Inline styles: Svelte and the layouts set `style` attributes, the
///   theme's CSS and the fonts of certificate designs are `<style>`
///   elements the app writes.
/// - `data:` and `blob:`: files chosen but not saved yet (images, fonts,
///   sounds, speech), and pictures the app draws.
/// - `frame-src 'self'`: the previews of race views, themes, layouts and
///   certificates.
/// - `form-action 'self'`: no form sends what is on the page to another
///   site (code on the page can still go there in other ways).
///
/// No `frame-ancestors`: pages of other sites may show the race views in a
/// frame.
const POLICY_BEFORE_CONNECT: &str = "default-src 'self'; \
     script-src 'self' 'wasm-unsafe-eval'; \
     style-src 'self' 'unsafe-inline'; \
     img-src 'self' data: blob:; \
     font-src 'self' data: blob:; \
     media-src 'self' data: blob:; \
     connect-src 'self'";

/// The rest of the policy after `connect-src`.
const POLICY_AFTER_CONNECT: &str = "; frame-src 'self'; \
     worker-src 'self' blob:; \
     object-src 'none'; \
     base-uri 'self'; \
     form-action 'self'";

/// The content security policy of a page asked for at `host` (the `Host`
/// header). The live connection's `ws:` and `wss:` addresses are named,
/// as older WebKit versions do not count them as `'self'`; a host that is
/// not a host name, an address and maybe a port is left out.
fn page_policy(host: Option<&str>) -> String {
    let sockets = match host {
        Some(host) if is_host(host) => format!(" ws://{host} wss://{host}"),
        _ => String::new(),
    };
    format!("{POLICY_BEFORE_CONNECT}{sockets}{POLICY_AFTER_CONNECT}")
}

/// Whether `host` is a host name or an address (IPv6 in brackets) with
/// maybe a port: nothing that could add to the policy.
fn is_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 300
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".-:[]".contains(&byte))
}

/// Gives the app's pages (`index.html` under whatever path) their content
/// security policy; files, the handbook and the API docs get none.
async fn with_policy(request: Request, next: Next) -> Response {
    let path = request.uri().path();
    let page = is_page(path) || path == "/index.html";
    let policy = page.then(|| {
        page_policy(
            request
                .headers()
                .get(header::HOST)
                .and_then(|value| value.to_str().ok()),
        )
    });
    let mut response = next.run(request).await;
    if let Some(value) = policy.and_then(|policy| HeaderValue::from_str(&policy).ok()) {
        response
            .headers_mut()
            .insert(header::CONTENT_SECURITY_POLICY, value);
    }
    response
}

/// Serves TypeScript's type files (`*.d.ts`, the type file for plugins,
/// `slotpilot-plugin.d.ts`) as text, which a browser shows, rather than as
/// the video type their extension `.ts` stands for elsewhere.
async fn type_files_as_text(request: Request, next: Next) -> Response {
    let type_file = request.uri().path().ends_with(".d.ts");
    let mut response = next.run(request).await;
    if type_file && response.headers().contains_key(header::CONTENT_TYPE) {
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/plain; charset=utf-8"),
        );
    }
    response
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
    async fn type_files_are_served_as_text() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), "<title>from disk").unwrap();
        std::fs::write(
            dir.path().join("example.d.ts"),
            "export type Example = string;\n",
        )
        .unwrap();
        for router in [
            router::<TestUi>(Source::Embedded),
            router::<TestUi>(Source::Dir(dir.path().into())),
        ] {
            let reply = get(router.clone(), "/example.d.ts", &[]).await;
            assert_eq!(reply.status, StatusCode::OK);
            assert_eq!(
                reply.headers[header::CONTENT_TYPE],
                "text/plain; charset=utf-8"
            );
            assert_eq!(reply.body, b"export type Example = string;\n");
            let reply = get(router, "/missing.d.ts", &[]).await;
            assert_eq!(reply.status, StatusCode::NOT_FOUND);
        }
    }

    /// The policy `reply` carries, or `""` without one.
    fn policy(reply: &Reply) -> &str {
        reply
            .headers
            .get(header::CONTENT_SECURITY_POLICY)
            .map_or("", |value| value.to_str().unwrap())
    }

    #[tokio::test]
    async fn the_pages_of_the_app_carry_a_content_security_policy() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), "<title>from disk").unwrap();
        for source in [Source::Embedded, Source::Dir(dir.path().into())] {
            let router = router::<TestUi>(source.clone());
            for path in [
                "/",
                "/index.html",
                "/view/slotpilot-tv?lanes=1,3",
                "/preset/tv-wohnzimmer",
                "/extensions",
                "/extensions/layouts/new",
                "/results",
            ] {
                let reply = get(router.clone(), path, &[("host", "track.local:8080")]).await;
                assert_eq!(reply.status, StatusCode::OK, "{source:?} {path}");
                assert_eq!(
                    policy(&reply),
                    "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; \
                     style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
                     font-src 'self' data: blob:; media-src 'self' data: blob:; \
                     connect-src 'self' ws://track.local:8080 wss://track.local:8080; \
                     frame-src 'self'; worker-src 'self' blob:; object-src 'none'; \
                     base-uri 'self'; form-action 'self'",
                    "{source:?} {path}"
                );
            }
        }
    }

    #[tokio::test]
    async fn the_live_connection_is_allowed_to_the_host_the_page_came_from() {
        let router = router::<TestUi>(Source::Embedded);
        for (host, sockets) in [
            ("localhost", " ws://localhost wss://localhost;"),
            (
                "192.168.1.20:8080",
                " ws://192.168.1.20:8080 wss://192.168.1.20:8080;",
            ),
            ("[::1]:8080", " ws://[::1]:8080 wss://[::1]:8080;"),
            (
                "Track-PC.home.arpa",
                " ws://Track-PC.home.arpa wss://Track-PC.home.arpa;",
            ),
        ] {
            let reply = get(router.clone(), "/", &[("host", host)]).await;
            assert!(
                policy(&reply).contains(&format!("; connect-src 'self'{sockets} frame-src")),
                "{host}: {}",
                policy(&reply)
            );
        }
        // A host that is no host name gets only `'self'`, which covers the
        // connection in current browsers; nothing of it gets into the policy.
        for host in [
            "evil; script-src *",
            "track.local:8080 https://elsewhere.example",
            "*",
            "track/../x",
            "",
        ] {
            let reply = get(router.clone(), "/", &[("host", host)]).await;
            assert!(
                policy(&reply).contains("; connect-src 'self'; frame-src"),
                "{host:?}: {}",
                policy(&reply)
            );
            assert!(!policy(&reply).contains("evil"));
        }
        let reply = get(router, "/", &[]).await;
        assert!(policy(&reply).contains("; connect-src 'self'; frame-src"));
    }

    #[tokio::test]
    async fn the_policy_lets_other_sites_embed_the_pages() {
        let router = router::<TestUi>(Source::Embedded);
        let reply = get(router, "/view/slotpilot-tv", &[("host", "track.local")]).await;
        assert!(!policy(&reply).is_empty());
        assert!(!policy(&reply).contains("frame-ancestors"));
        assert!(!reply.headers.contains_key(header::X_FRAME_OPTIONS));
    }

    #[tokio::test]
    async fn files_and_answers_outside_the_pages_carry_no_policy() {
        let router = router::<TestUi>(Source::Embedded);
        for path in ["/assets/app-1a2b.js", "/assets/missing.js", "/api/nothing"] {
            let reply = get(router.clone(), path, &[("host", "track.local")]).await;
            assert_eq!(policy(&reply), "", "{path}");
        }
    }

    #[tokio::test]
    async fn without_a_ui_every_page_says_how_to_get_one() {
        let router = router::<TestUi>(Source::Missing);
        let reply = get(router, "/", &[]).await;
        assert_eq!(reply.status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(reply.body, MISSING_TEXT.as_bytes());
    }
}
