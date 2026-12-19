//! Serving the user handbook under `/docs`: the book `mdbook build
//! docs/user` leaves in `docs/user/book`, embedded in the binary, or a
//! folder named by `SLOTPILOT_DOCS_DIR`, which wins.
//!
//! Release builds carry the files in the binary. Debug builds read them
//! from `docs/user/book` of the source tree at run time, so a new
//! `mdbook build` shows without recompiling. Without a book, `/docs` says
//! how to build one.

use std::path::Path;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, HeaderValue, Method, Request, StatusCode, Uri, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use rust_embed::RustEmbed;
use tower::ServiceExt;
use tower_http::services::{ServeDir, ServeFile};

use crate::assets::{self, Source};

/// The built handbook, as `mdbook build docs/user` left it. Missing is
/// allowed, so the service builds before the book.
#[derive(RustEmbed)]
#[folder = "../../docs/user/book"]
#[allow_missing = true]
pub struct BuiltDocs;

/// How to build the handbook, for the start-up message.
pub const BUILD: &str = "mdbook build docs/user";

/// The answer under `/docs` when there is no handbook.
pub const MISSING_TEXT: &str = "\
This SlotPilot service was built without its handbook.
Build it with `mdbook build docs/user` and then the service again,
or point SLOTPILOT_DOCS_DIR at a folder with a built handbook.
";

/// Where the handbook is served; the book is built for it
/// (`site-url` in `docs/user/book.toml`).
const PREFIX: &str = "/docs/";

/// How long browsers may keep a file whose name carries its hash.
const IMMUTABLE: &str = "public, max-age=31536000, immutable";

/// The router serving the handbook under `/docs` from `source`, with the
/// files of `E` as the embedded ones. Its routes come before the UI's
/// fallback, so no path under `/docs` ever gets the app's page. Anyone may
/// read it, without a login.
pub fn router<E: RustEmbed + Send + Sync + 'static>(source: Source) -> Router {
    let source = Arc::new(source);
    let serve = move |method: Method, uri: Uri, headers: HeaderMap| {
        let source = source.clone();
        async move { serve::<E>(&source, method, &uri, headers).await }
    };
    Router::new()
        .route("/docs", get(to_the_book))
        .route(PREFIX, get(serve.clone()))
        .route("/docs/{*path}", get(serve))
}

/// `/docs` itself: on to `/docs/`, where the book's relative links work.
async fn to_the_book(uri: Uri) -> Redirect {
    match uri.query() {
        Some(query) => Redirect::temporary(&format!("{PREFIX}?{query}")),
        None => Redirect::temporary(PREFIX),
    }
}

/// Whether the name of the file at `path` carries the hash of its content,
/// as mdBook names the files beside its pages (`book-609e4cb8.js`,
/// `css/general-e96d0476.css`): eight lowercase hex digits after a dash
/// before the first dot. Pages themselves never count.
fn is_hashed(path: &str) -> bool {
    if path.ends_with(".html") {
        return false;
    }
    let name = path.rsplit('/').next().unwrap_or_default();
    let stem = name.split('.').next().unwrap_or_default();
    stem.rsplit_once('-').is_some_and(|(before, hash)| {
        !before.is_empty()
            && hash.len() == 8
            && hash
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    })
}

/// How long browsers may keep the file at `path`: for good if its name
/// carries its hash, else they ask again each time.
fn cache_for(path: &str) -> &'static str {
    if is_hashed(path) {
        IMMUTABLE
    } else {
        "no-cache"
    }
}

/// Serves the file a path under `/docs/` names, `index.html` for a folder,
/// the book's `404.html` with status 404 for one that is not there.
async fn serve<E: RustEmbed>(
    source: &Source,
    method: Method,
    uri: &Uri,
    headers: HeaderMap,
) -> Response {
    let path = uri.path().strip_prefix(PREFIX).unwrap_or_default();
    let file = if path.is_empty() || path.ends_with('/') {
        format!("{path}index.html")
    } else {
        path.to_owned()
    };
    match source {
        Source::Embedded if assets::has_index::<E>() => {
            assets::embedded_file::<E>(&file, &headers, cache_for(&file)).unwrap_or_else(|| {
                // Never "not modified": the ETag asked with may be a page's.
                let page = assets::embedded_file::<E>("404.html", &HeaderMap::new(), "no-cache");
                not_found(page)
            })
        }
        Source::Dir(dir) if dir.join("index.html").is_file() => {
            from_folder(dir, method, &file, headers).await
        }
        _ => assets::missing(MISSING_TEXT),
    }
}

/// `page` (the book's own page for one not found, if it has one) with
/// status 404 and without the page's ETag, which is no answer's for this
/// path.
fn not_found(page: Option<Response>) -> Response {
    let mut response = page.unwrap_or_else(|| StatusCode::NOT_FOUND.into_response());
    *response.status_mut() = StatusCode::NOT_FOUND;
    let headers = response.headers_mut();
    headers.remove(header::ETAG);
    headers.remove(header::LAST_MODIFIED);
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response
}

/// Serves `file` from the book in `dir`; `ServeDir` decodes the path and
/// keeps it inside the folder.
async fn from_folder(dir: &Path, method: Method, file: &str, headers: HeaderMap) -> Response {
    let not_found_page = ServeFile::new(dir.join("404.html"));
    let request = Uri::builder()
        .path_and_query(format!("/{file}"))
        .build()
        .ok()
        .filter(|_| assets::is_inside(file))
        .and_then(|uri| {
            let mut request = Request::builder()
                .method(method)
                .uri(uri)
                .body(Body::empty())
                .ok()?;
            *request.headers_mut() = headers;
            Some(request)
        });
    let Some(request) = request else {
        let page = not_found_page
            .oneshot(Request::new(Body::empty()))
            .await
            .map(IntoResponse::into_response)
            .ok()
            .filter(|response| response.status().is_success());
        return not_found(page);
    };
    let files = ServeDir::new(dir)
        .append_index_html_on_directories(false)
        .not_found_service(not_found_page);
    let mut response = files.oneshot(request).await.into_response();
    if response.status() == StatusCode::NOT_FOUND {
        return not_found(Some(response));
    }
    let cache = if response.status().is_success() || response.status() == StatusCode::NOT_MODIFIED {
        cache_for(file)
    } else {
        "no-cache"
    };
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    response
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use axum::body::Body;
    use axum::http::{HeaderMap, Method, StatusCode, header};

    use super::*;
    use crate::test_support::{self, Login, Reply};

    /// A tiny built handbook for the tests, as mdBook names its files.
    #[derive(RustEmbed)]
    #[folder = "test-docs"]
    struct TestDocs;

    #[derive(RustEmbed)]
    #[folder = "test-docs-missing"]
    #[allow_missing = true]
    struct NoDocs;

    /// The handbook beside a UI from `ui`, as `main` puts them together.
    fn service(docs: Source, ui: &Path) -> Router {
        crate::json_errors::json(
            router::<TestDocs>(docs).merge(crate::ui::router::<TestDocs>(Source::Dir(ui.into()))),
        )
    }

    /// A folder holding a UI whose every page says so.
    fn ui_dir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), "<title>the ui").unwrap();
        dir
    }

    /// A folder holding a book like the test one in `book/`, and beside it
    /// a file nothing may serve.
    fn book_dir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Cargo.toml"), "[package]").unwrap();
        for file in TestDocs::iter() {
            let path = dir.path().join("book").join(file.as_ref());
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, TestDocs::get(&file).unwrap().data).unwrap();
        }
        dir
    }

    async fn get(service: &Router, path: &str, headers: &[(&str, &str)]) -> Reply {
        let mut request = test_support::request(Method::GET, path, Login::None);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        test_support::send(service, request.body(Body::empty()).unwrap()).await
    }

    fn text(reply: &Reply) -> String {
        String::from_utf8(reply.bytes.to_vec()).unwrap()
    }

    fn header(headers: &HeaderMap, name: header::HeaderName) -> &str {
        headers
            .get(name)
            .map_or("", |value| value.to_str().unwrap())
    }

    /// Both ways a book may come, each with a UI beside it.
    fn with_a_book() -> Vec<(&'static str, Router, Vec<tempfile::TempDir>)> {
        let ui = ui_dir();
        let book = book_dir();
        vec![
            (
                "embedded",
                service(Source::Embedded, ui.path()),
                vec![ui_dir()],
            ),
            (
                "folder",
                service(Source::Dir(book.path().join("book")), ui.path()),
                vec![ui, book],
            ),
        ]
    }

    #[tokio::test]
    async fn the_handbook_without_a_slash_goes_to_it_with_one() {
        for (how, service, _dirs) in with_a_book() {
            let reply = get(&service, "/docs", &[]).await;
            assert_eq!(reply.status, StatusCode::TEMPORARY_REDIRECT, "{how}");
            assert_eq!(header(&reply.headers, header::LOCATION), "/docs/", "{how}");
            let reply = get(&service, "/docs?search=lap", &[]).await;
            assert_eq!(
                header(&reply.headers, header::LOCATION),
                "/docs/?search=lap",
                "{how}"
            );
        }
    }

    #[tokio::test]
    async fn the_handbook_opens_at_its_index_page_without_a_login() {
        for (how, service, _dirs) in with_a_book() {
            let reply = get(&service, "/docs/", &[]).await;
            assert_eq!(reply.status, StatusCode::OK, "{how}");
            assert!(text(&reply).contains("<title>handbook"), "{how}");
            assert!(
                header(&reply.headers, header::CONTENT_TYPE).starts_with("text/html"),
                "{how}"
            );
            assert_eq!(
                header(&reply.headers, header::CACHE_CONTROL),
                "no-cache",
                "{how}"
            );
            let reply = get(&service, "/docs/introduction.html", &[]).await;
            assert_eq!(reply.status, StatusCode::OK, "{how}");
            assert!(text(&reply).contains("<title>introduction"), "{how}");
            assert_eq!(
                header(&reply.headers, header::CACHE_CONTROL),
                "no-cache",
                "{how}"
            );
            // The app's content security policy is not the handbook's.
            for path in ["/docs/", "/docs/introduction.html"] {
                let reply = get(&service, path, &[]).await;
                assert_eq!(
                    header(&reply.headers, header::CONTENT_SECURITY_POLICY),
                    "",
                    "{how} {path}"
                );
            }
        }
    }

    #[tokio::test]
    async fn a_folder_with_an_index_page_opens_at_it() {
        for (how, service, _dirs) in with_a_book() {
            let reply = get(&service, "/docs/guide/", &[]).await;
            assert_eq!(reply.status, StatusCode::OK, "{how}");
            assert!(text(&reply).contains("<title>guide"), "{how}");
        }
    }

    #[tokio::test]
    async fn files_with_a_hash_in_their_name_may_be_kept() {
        for (how, service, _dirs) in with_a_book() {
            for (path, kind) in [
                ("/docs/book-1a2b3c4d.js", "text/javascript"),
                ("/docs/css/general-0a1b2c3d.css", "text/css"),
                ("/docs/fonts/open-sans-regular-2e3b1d34.woff2", "font/woff2"),
            ] {
                let reply = get(&service, path, &[]).await;
                assert_eq!(reply.status, StatusCode::OK, "{how} {path}");
                assert_eq!(
                    header(&reply.headers, header::CONTENT_TYPE),
                    kind,
                    "{how} {path}"
                );
                assert_eq!(
                    header(&reply.headers, header::CACHE_CONTROL),
                    IMMUTABLE,
                    "{how} {path}"
                );
            }
            let reply = get(&service, "/docs/fonts/OPEN-SANS-LICENSE.txt", &[]).await;
            assert_eq!(reply.status, StatusCode::OK, "{how}");
            assert!(
                header(&reply.headers, header::CONTENT_TYPE).starts_with("text/plain"),
                "{how}"
            );
            assert_eq!(
                header(&reply.headers, header::CACHE_CONTROL),
                "no-cache",
                "{how}"
            );
        }
    }

    #[tokio::test]
    async fn an_unknown_page_gets_the_books_own_not_found_page() {
        for (how, service, _dirs) in with_a_book() {
            for path in [
                "/docs/nope.html",
                "/docs/nope",
                "/docs/operations/network",
                "/docs/guide",
                "/docs/css/missing-12345678.css",
            ] {
                let reply = get(&service, path, &[]).await;
                assert_eq!(reply.status, StatusCode::NOT_FOUND, "{how} {path}");
                let body = text(&reply);
                assert!(body.contains("<title>not found"), "{how} {path}: {body}");
                assert_eq!(
                    header(&reply.headers, header::CACHE_CONTROL),
                    "no-cache",
                    "{how} {path}"
                );
                assert!(!reply.headers.contains_key(header::ETAG), "{how} {path}");
                assert!(
                    !reply.headers.contains_key(header::LAST_MODIFIED),
                    "{how} {path}"
                );
            }
        }
    }

    #[tokio::test]
    async fn without_its_own_not_found_page_an_unknown_page_is_just_not_found() {
        let ui = ui_dir();
        let book = book_dir();
        std::fs::remove_file(book.path().join("book/404.html")).unwrap();
        let service = service(Source::Dir(book.path().join("book")), ui.path());
        let reply = get(&service, "/docs/nope", &[]).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert!(!text(&reply).contains("the ui"));
    }

    #[tokio::test]
    async fn nothing_outside_the_book_is_served() {
        for (how, service, _dirs) in with_a_book() {
            for path in [
                "/docs/../Cargo.toml",
                "/docs/%2e%2e/Cargo.toml",
                "/docs/..%2fCargo.toml",
                "/docs/css/../../Cargo.toml",
                "/docs//etc/passwd",
                "/docs/..\\Cargo.toml",
                "/docs/C:/Windows/win.ini",
            ] {
                let reply = get(&service, path, &[]).await;
                assert_eq!(reply.status, StatusCode::NOT_FOUND, "{how} {path}");
                assert!(!text(&reply).contains("[package]"), "{how} {path}");
            }
        }
    }

    #[tokio::test]
    async fn an_unchanged_page_is_not_sent_again() {
        let ui = ui_dir();
        let service = service(Source::Embedded, ui.path());
        let reply = get(&service, "/docs/", &[]).await;
        let etag = header(&reply.headers, header::ETAG).to_owned();
        assert!(!etag.is_empty());
        let reply = get(&service, "/docs/", &[("if-none-match", &etag)]).await;
        assert_eq!(reply.status, StatusCode::NOT_MODIFIED);
        let reply = get(&service, "/docs/nope.html", &[("if-none-match", &etag)]).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn the_handbook_never_falls_back_to_the_ui() {
        let ui = ui_dir();
        for source in [Source::Embedded, Source::Missing] {
            let service = service(source.clone(), ui.path());
            for path in ["/docs/nope", "/docs/a/b/c", "/docs/x.js"] {
                let reply = get(&service, path, &[]).await;
                assert!(!text(&reply).contains("the ui"), "{source:?} {path}");
            }
        }
        // Pages of the UI are still its own.
        let service = service(Source::Embedded, ui.path());
        let reply = get(&service, "/results", &[]).await;
        assert_eq!(text(&reply), "<title>the ui");
        let reply = get(&service, "/documents", &[]).await;
        assert_eq!(text(&reply), "<title>the ui");
    }

    #[tokio::test]
    async fn only_reading_is_allowed() {
        for (how, service, _dirs) in with_a_book() {
            for (method, status) in [
                (Method::POST, StatusCode::METHOD_NOT_ALLOWED),
                (Method::PUT, StatusCode::METHOD_NOT_ALLOWED),
                (Method::HEAD, StatusCode::OK),
            ] {
                let request = test_support::request(method.clone(), "/docs/", Login::None)
                    .body(Body::empty())
                    .unwrap();
                let reply = test_support::send(&service, request).await;
                assert_eq!(reply.status, status, "{how} {method}");
            }
        }
    }

    #[tokio::test]
    async fn without_a_book_the_handbook_says_how_to_build_it() {
        let ui = ui_dir();
        let empty = tempfile::tempdir().unwrap();
        for source in [
            Source::Missing,
            Source::Dir(empty.path().into()),
            Source::Dir(empty.path().join("not-there")),
        ] {
            let service = crate::json_errors::json(
                router::<NoDocs>(source.clone())
                    .merge(crate::ui::router::<NoDocs>(Source::Dir(ui.path().into()))),
            );
            for path in ["/docs/", "/docs/introduction.html", "/docs/css/x.css"] {
                let reply = get(&service, path, &[]).await;
                assert_eq!(
                    reply.status,
                    StatusCode::SERVICE_UNAVAILABLE,
                    "{source:?} {path}"
                );
                assert_eq!(text(&reply), MISSING_TEXT, "{source:?} {path}");
                assert!(MISSING_TEXT.contains("mdbook build docs/user"));
            }
            let reply = get(&service, "/docs", &[]).await;
            assert_eq!(reply.status, StatusCode::TEMPORARY_REDIRECT, "{source:?}");
        }
        // Embedded files without a book are none either.
        let service = router::<NoDocs>(Source::Embedded);
        let reply = get(&service, "/docs/", &[]).await;
        assert_eq!(reply.status, StatusCode::SERVICE_UNAVAILABLE);
    }

    #[test]
    fn the_folder_override_wins_and_the_book_needs_an_index_page() {
        assert!(crate::assets::has_index::<TestDocs>());
        assert!(!crate::assets::has_index::<NoDocs>());
        assert_eq!(
            crate::assets::choose(
                Some("my/book".into()),
                crate::assets::has_index::<TestDocs>()
            ),
            Source::Dir("my/book".into())
        );
        assert_eq!(
            crate::assets::choose(None, crate::assets::has_index::<TestDocs>()),
            Source::Embedded
        );
        assert_eq!(
            crate::assets::choose(None, crate::assets::has_index::<NoDocs>()),
            Source::Missing
        );
    }

    #[test]
    fn hashed_names_are_told_apart() {
        for path in [
            "book-609e4cb8.js",
            "css/general-e96d0476.css",
            "clipboard-1626706a.min.js",
            "fonts/open-sans-v17-all-charsets-300-7736aa35.woff2",
            "favicon-de23e50b.svg",
        ] {
            assert!(is_hashed(path), "{path}");
        }
        for path in [
            "index.html",
            "race-control/deadbeef-12345678.html",
            "fonts/OPEN-SANS-LICENSE.txt",
            "book.js",
            "book-609e4cb.js",
            "book-609E4CB8.js",
            "book-609e4cbx.js",
            ".nojekyll",
        ] {
            assert!(!is_hashed(path), "{path}");
        }
    }
}
