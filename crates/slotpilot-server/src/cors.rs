//! Cross-origin reading of public data: pages served from elsewhere (say,
//! an overlay for a video stream) may read with `GET` and `HEAD` what anyone
//! in the network may read without a login, such as results, records and
//! the run under way. Those answers carry `Access-Control-Allow-Origin: *`,
//! never `Access-Control-Allow-Credentials`, so browsers send no cookies
//! with them. Endpoints that need a login, and any other method, get no CORS
//! headers, so browsers keep other pages from them.

use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::http::{Method, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use tower::{Layer, ServiceExt};
use tower_http::cors::{Any, CorsLayer};

/// The endpoints anyone may read without a login, as route paths
/// (`{…}` stands for one part of the path).
const PUBLIC_READS: &[&str] = &[
    "/api/openapi.json",
    "/api/about",
    "/api/about/licenses",
    "/api/results",
    "/api/results/{id}",
    "/api/results/{id}/export.json",
    "/api/results/{id}/export.csv",
    "/api/results/{id}/events.csv",
    "/api/results/{id}/timing.csv",
    "/api/records",
    "/api/run",
    "/api/drivers/{id}/photo",
    "/api/speech",
    "/api/speech/voices",
    "/api/qr",
    "/api/presets/{slug}",
];

/// How long browsers may keep the answer to a preflight request.
const PREFLIGHT_MAX_AGE: Duration = Duration::from_secs(60 * 60);

/// Whether `path` is that of a route `pattern`.
fn matches(pattern: &str, path: &str) -> bool {
    let mut parts = path.split('/');
    let mut wanted = pattern.split('/');
    loop {
        match (wanted.next(), parts.next()) {
            (None, None) => return true,
            (Some(want), Some(part)) if want.starts_with('{') && !part.is_empty() => {}
            (Some(want), Some(part)) if want == part => {}
            _ => return false,
        }
    }
}

fn is_public_read(request: &Request) -> bool {
    matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    ) && PUBLIC_READS
        .iter()
        .any(|pattern| matches(pattern, request.uri().path()))
}

fn cors() -> CorsLayer {
    CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET, Method::HEAD])
        .allow_headers(Any)
        // The file name of a download.
        .expose_headers([header::CONTENT_DISPOSITION])
        .max_age(PREFLIGHT_MAX_AGE)
}

async fn public_reads(request: Request, next: Next) -> Response {
    if is_public_read(&request) {
        match cors().layer(next).oneshot(request).await {
            Ok(response) => response,
            Err(never) => match never {},
        }
    } else {
        next.run(request).await
    }
}

/// `router` with cross-origin reading of its public endpoints.
pub fn public<S: Clone + Send + Sync + 'static>(router: Router<S>) -> Router<S> {
    router.layer(middleware::from_fn(public_reads))
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{HeaderMap, StatusCode};
    use axum::routing::get;

    use super::*;

    const ORIGIN: &str = "http://overlay.example:3000";

    fn router() -> Router {
        public(
            Router::new()
                .route("/api/results", get(|| async { "[]" }))
                .route("/api/users", get(|| async { "[]" }))
                .route(
                    "/api/presets/{slug}",
                    get(|| async { "{}" }).delete(|| async { StatusCode::NO_CONTENT }),
                )
                .merge(crate::openapi::serve(crate::about_api::router())),
        )
    }

    async fn send(method: Method, path: &str, headers: &[(&str, &str)]) -> (StatusCode, HeaderMap) {
        let mut request = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = router()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        (response.status(), response.headers().clone())
    }

    fn allowed_origin(headers: &HeaderMap) -> Option<&str> {
        headers
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .map(|value| value.to_str().unwrap())
    }

    #[test]
    fn matches_route_paths() {
        assert!(matches("/api/results", "/api/results"));
        assert!(matches("/api/results/{id}", "/api/results/abc"));
        assert!(matches("/api/drivers/{id}/photo", "/api/drivers/7/photo"));
        assert!(!matches("/api/results/{id}", "/api/results"));
        assert!(!matches("/api/results/{id}", "/api/results/"));
        assert!(!matches("/api/results/{id}", "/api/results/abc/penalties"));
        assert!(!matches("/api/drivers/{id}/photo", "/api/drivers/7"));
        assert!(!matches("/api/run", "/api/runs"));
    }

    #[tokio::test]
    async fn public_data_may_be_read_from_other_pages_without_cookies() {
        for path in [
            "/api/results",
            "/api/presets/tv",
            "/api/openapi.json",
            "/api/about",
        ] {
            let (status, headers) = send(Method::GET, path, &[("origin", ORIGIN)]).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(allowed_origin(&headers), Some("*"), "{path}");
            assert!(
                !headers.contains_key(header::ACCESS_CONTROL_ALLOW_CREDENTIALS),
                "{path}"
            );
        }
        let (_, headers) = send(Method::HEAD, "/api/results", &[("origin", ORIGIN)]).await;
        assert_eq!(allowed_origin(&headers), Some("*"));
    }

    #[tokio::test]
    async fn endpoints_that_need_a_login_stay_closed_to_other_pages() {
        let (_, headers) = send(Method::GET, "/api/users", &[("origin", ORIGIN)]).await;
        assert_eq!(allowed_origin(&headers), None);
        // The same path as a public read, but a change.
        let (_, headers) = send(Method::DELETE, "/api/presets/tv", &[("origin", ORIGIN)]).await;
        assert_eq!(allowed_origin(&headers), None);
    }

    #[tokio::test]
    async fn preflight_allows_reading_public_data_only() {
        async fn preflight(path: &str, method: &str) -> (StatusCode, HeaderMap) {
            let headers = [
                ("origin", ORIGIN),
                ("access-control-request-method", method),
                ("access-control-request-headers", "if-none-match"),
            ];
            send(Method::OPTIONS, path, &headers).await
        }
        let (status, headers) = preflight("/api/results", "GET").await;
        assert!(status.is_success());
        assert_eq!(allowed_origin(&headers), Some("*"));
        let methods = headers[header::ACCESS_CONTROL_ALLOW_METHODS]
            .to_str()
            .unwrap();
        assert!(
            methods.contains("GET") && !methods.contains("DELETE"),
            "{methods}"
        );
        assert!(!headers.contains_key(header::ACCESS_CONTROL_ALLOW_CREDENTIALS));

        // A change to a public path is not allowed: the browser sees DELETE
        // is not among the allowed methods.
        let (_, headers) = preflight("/api/presets/tv", "DELETE").await;
        let methods = headers[header::ACCESS_CONTROL_ALLOW_METHODS]
            .to_str()
            .unwrap();
        assert!(!methods.contains("DELETE"), "{methods}");

        let (_, headers) = preflight("/api/users", "GET").await;
        assert_eq!(allowed_origin(&headers), None);
    }
}
