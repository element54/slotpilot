//! Cross-origin requests from pages served elsewhere.
//!
//! - Public data: pages from anywhere (say, an overlay for a video stream)
//!   may read with `GET` and `HEAD` what anyone in the network may read
//!   without a login, such as results, records and the run under way. Those
//!   answers carry `Access-Control-Allow-Origin: *`.
//! - Allowed web addresses: pages from an origin that administrators
//!   allowed (`GET`/`PUT /api/settings/cors`, kept in the database) may
//!   call every endpoint under `/api/` with any method. They need an API
//!   token (`Authorization: Bearer`): the login cookie never counts from a
//!   foreign page (`same_origin_only`), and no answer carries
//!   `Access-Control-Allow-Credentials`, so browsers send no cookies.
//!
//! Anything else gets no CORS headers, so browsers keep other pages from it.

use std::time::Duration;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, header};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tower::{Layer, ServiceExt};
use tower_http::cors::{AllowHeaders, AllowOrigin, Any, CorsLayer};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin, same_origin_only};
use crate::auth::Auth;

/// The endpoints anyone may read without a login, as route paths
/// (`{…}` stands for one part of the path, `{*…}` at the end for the
/// rest of it, one part or more).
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
    "/api/results/{id}/replay",
    "/api/records",
    "/api/records/ghosts",
    "/api/statistics",
    "/api/statistics/activity",
    "/api/statistics/drivers/{id}",
    "/api/statistics/cars/{id}",
    "/api/statistics/teams/{id}",
    "/api/statistics/duel",
    "/api/series",
    "/api/series/schemes",
    "/api/series/{id}",
    "/api/series/{id}/export.json",
    "/api/series/{id}/export.csv",
    "/api/evenings",
    "/api/evenings/templates",
    "/api/evenings/{id}",
    "/api/evenings/{id}/export.json",
    "/api/evenings/{id}/export.csv",
    "/api/run",
    "/api/slideshow",
    "/api/slideshow/images/{id}",
    "/api/drivers/{id}/photo",
    "/api/drivers/{id}/melody",
    "/api/teams/{id}/melody",
    "/api/cars/{id}/photo",
    "/api/tracks/{id}/logo",
    "/api/foreign-tracks/{uuid}/logo",
    "/api/speech",
    "/api/speech/voices",
    "/api/qr",
    "/api/signup",
    "/api/signup/status",
    "/api/signup/wifi-qr",
    "/api/signup/codes",
    "/api/display-address",
    "/api/settings/certificates",
    "/api/settings/print",
    "/api/print-logo",
    "/api/presets",
    "/api/presets/{slug}",
    "/api/preview/sample",
    "/api/extensions/{id}/files/{*path}",
    "/api/extensions/{id}/v/{checksum}/{*path}",
    "/api/appearance",
    "/api/themes",
    "/api/themes/{package}",
    "/api/themes/{package}/{part}",
    "/api/certificate-designs",
    "/api/certificate-designs/{package}/{part}",
    "/api/layouts",
    "/api/layouts/{package}/{part}",
    "/api/views",
];

/// How many web addresses may be allowed.
pub const MAX_ORIGINS: usize = 32;

/// How long browsers may keep the answer to a preflight request.
const PREFLIGHT_MAX_AGE: Duration = Duration::from_secs(60 * 60);

/// Whether `path` is that of a route `pattern`.
fn matches(pattern: &str, path: &str) -> bool {
    let mut parts = path.split('/');
    let mut wanted = pattern.split('/');
    loop {
        match (wanted.next(), parts.next()) {
            (None, None) => return true,
            // The rest of the path: one part or more, none of them empty.
            (Some(want), Some(part)) if want.starts_with("{*") => {
                return !part.is_empty() && parts.all(|part| !part.is_empty());
            }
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

/// `text` as browsers send it in `Origin`: `http` or `https`, `://`, the
/// host in lower case and a port unless it is the scheme's default; `None`
/// unless it is a web address with nothing more (no path, query, user).
/// A single `/` at the end is dropped.
pub fn normalize_origin(text: &str) -> Option<String> {
    let text = text.trim();
    let text = text.strip_suffix('/').unwrap_or(text);
    let (scheme, rest) = text.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "http" => "80",
        "https" => "443",
        _ => return None,
    };
    let rest = rest.to_ascii_lowercase();
    let (host, port) = if let Some(inner) = rest.strip_prefix('[') {
        // An IPv6 address.
        let (address, after) = inner.split_once(']')?;
        if address.is_empty()
            || !address
                .chars()
                .all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.')
        {
            return None;
        }
        let port = match after {
            "" => None,
            _ => Some(after.strip_prefix(':')?),
        };
        (format!("[{address}]"), port)
    } else {
        let (host, port) = match rest.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (rest.as_str(), None),
        };
        let valid = !host.is_empty()
            && !host.starts_with(['.', '-'])
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
        if !valid {
            return None;
        }
        (host.to_owned(), port)
    };
    let port = match port {
        None => None,
        Some(port) => {
            let number: u16 = port
                .parse()
                .ok()
                .filter(|_| port.chars().all(|c| c.is_ascii_digit()))?;
            (number != 0).then_some(())?;
            (port != default_port).then(|| number.to_string())
        }
    };
    Some(match port {
        Some(port) => format!("{scheme}://{host}:{port}"),
        None => format!("{scheme}://{host}"),
    })
}

fn public_cors() -> CorsLayer {
    CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([Method::GET, Method::HEAD])
        .allow_headers(Any)
        // The file name of a download.
        .expose_headers([header::CONTENT_DISPOSITION])
        .max_age(PREFLIGHT_MAX_AGE)
}

fn allowed_cors(origin: HeaderValue) -> CorsLayer {
    CorsLayer::new()
        .allow_origin(AllowOrigin::exact(origin))
        .allow_methods([
            Method::GET,
            Method::HEAD,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ])
        // Every header the page asks for, named back one by one: browsers
        // never take `*` to cover `Authorization`, which these pages need
        // for their token. Mirroring also lets through any header a
        // program adds, which a fixed list would refuse.
        .allow_headers(AllowHeaders::mirror_request())
        .expose_headers([
            header::CONTENT_DISPOSITION,
            header::RETRY_AFTER,
            header::ALLOW,
        ])
        .max_age(PREFLIGHT_MAX_AGE)
}

async fn with(layer: CorsLayer, request: Request, next: Next) -> Response {
    match layer.layer(next).oneshot(request).await {
        Ok(response) => response,
        Err(never) => match never {},
    }
}

/// The `Origin` of a request from a page of another site, if any.
fn foreign_origin(headers: &HeaderMap) -> Option<HeaderValue> {
    let origin = headers.get(header::ORIGIN)?;
    (!same_origin(headers)).then(|| origin.clone())
}

async fn cross_origin(State(auth): State<Auth>, request: Request, next: Next) -> Response {
    if request.uri().path().starts_with("/api/")
        && let Some(origin) = foreign_origin(request.headers())
        && let Some(normalized) = origin.to_str().ok().and_then(normalize_origin)
    {
        let allowed = tokio::task::spawn_blocking(move || auth.allows_origin(&normalized))
            .await
            .unwrap_or(false);
        if allowed {
            return with(allowed_cors(origin), request, next).await;
        }
    }
    if is_public_read(&request) {
        with(public_cors(), request, next).await
    } else {
        next.run(request).await
    }
}

/// `router` with cross-origin requests as this module describes.
pub fn cross_origins<S: Clone + Send + Sync + 'static>(router: Router<S>, auth: Auth) -> Router<S> {
    router.layer(middleware::from_fn_with_state(auth, cross_origin))
}

pub fn router(auth: Auth) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(auth)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<Auth> {
    OpenApiRouter::new().routes(routes!(origins, set_origins))
}

/// The web addresses whose pages may call every endpoint with an API token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct CorsSettings {
    /// Origins such as `http://overlay.local:3000`: `http` or `https`, a
    /// host and maybe a port; kept in the form browsers send in `Origin`.
    origins: Vec<String>,
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| {
            tracing::error!("{error}");
            Err(ApiError::Code(ErrorCode::Internal))
        })
}

/// Read the allowed web addresses
///
/// The origins whose pages may call every endpoint with an API token. Not
/// with an API token (`login_only`).
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/settings/cors",
    tag = "settings",
    operation_id = "getCorsSettings",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The allowed web addresses", body = CorsSettings),
        (status = UNAUTHORIZED, description = "No valid login (`unauthorized`)"),
        (status = FORBIDDEN, description = "Not an administrator (`forbidden`), or an API \
                                            token (`login_only`)"),
    )
)]
async fn origins(State(auth): State<Auth>, headers: HeaderMap) -> ApiResult<Json<CorsSettings>> {
    let token = credential(&headers);
    let origins = blocking(move || Ok(auth.cors_origins(token.as_deref())?)).await?;
    Ok(Json(CorsSettings { origins }))
}

/// Change the allowed web addresses
///
/// Replaces the list. Each address is kept as browsers send it in
/// `Origin` (lower case, without a default port or a `/` at the end);
/// the same one twice is kept once. Not with an API token (`login_only`).
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/settings/cors",
    tag = "settings",
    operation_id = "setCorsSettings",
    extensions(("x-stability" = json!("experimental"))),
    request_body = CorsSettings,
    responses(
        (status = OK, description = "The web addresses as saved", body = CorsSettings),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or an \
                                              address that is no web address or more than 32 \
                                              (`invalid_origin`)"),
        (status = UNAUTHORIZED, description = "No valid login (`unauthorized`)"),
        (status = FORBIDDEN, description = "Not an administrator, or a page of another site \
                                            without an API token (`forbidden`), or an API \
                                            token (`login_only`)"),
    )
)]
async fn set_origins(
    State(auth): State<Auth>,
    headers: HeaderMap,
    body: Result<Json<CorsSettings>, JsonRejection>,
) -> ApiResult<Json<CorsSettings>> {
    let Json(body) = body?;
    let mut origins: Vec<String> = Vec::new();
    for text in &body.origins {
        let origin = normalize_origin(text).ok_or(ApiError::Code(ErrorCode::InvalidOrigin))?;
        if !origins.contains(&origin) {
            origins.push(origin);
        }
    }
    if origins.len() > MAX_ORIGINS {
        return Err(ApiError::Code(ErrorCode::InvalidOrigin));
    }
    let token = credential(&headers);
    let saved = origins.clone();
    blocking(move || Ok(auth.set_cors_origins(token.as_deref(), &saved)?)).await?;
    Ok(Json(CorsSettings { origins }))
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{HeaderMap, StatusCode};
    use serde_json::{Value, json};

    use crate::api::SESSION_COOKIE;
    use axum::routing::get;

    use super::*;
    use crate::test_support::{self, Login};

    const ORIGIN: &str = "http://overlay.example:3000";

    /// Reads that need no login but are not in `PUBLIC_READS`, each with
    /// the reason.
    const NOT_PUBLIC_READS: &[(&str, &str)] = &[
        (
            "/api/data-imports/progress",
            "only the page that imports needs it",
        ),
        (
            "/api/me",
            "answers about the caller's own login, which a page from elsewhere \
         does not have: the cookie never counts there",
        ),
    ];

    /// An `Auth` with the administrator Anna, and her login.
    fn auth() -> (Auth, String) {
        let auth = Auth::new(slotpilot_store::Database::open_in_memory().unwrap());
        let admin = auth.setup("Anna", "anna-password").unwrap().token;
        (auth, admin)
    }

    fn router() -> Router {
        router_with(auth().0)
    }

    fn router_with(auth: Auth) -> Router {
        cross_origins(
            Router::new()
                .route("/api/results", get(|| async { "[]" }))
                .route("/api/users", get(|| async { "[]" }))
                .route(
                    "/api/presets/{slug}",
                    get(|| async { "{}" }).delete(|| async { StatusCode::NO_CONTENT }),
                )
                .merge(crate::openapi::serve(crate::about_api::router()))
                .merge(super::router(auth.clone()).split_for_parts().0),
            auth,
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

    #[test]
    fn matches_the_rest_of_a_path() {
        let files = "/api/extensions/{id}/files/{*path}";
        assert!(matches(files, "/api/extensions/club/files/logo.svg"));
        assert!(matches(files, "/api/extensions/club/files/images/logo.svg"));
        assert!(matches(files, "/api/extensions/club/files/a/b/c/d.woff2"));
        assert!(!matches(files, "/api/extensions/club/files"));
        assert!(!matches(files, "/api/extensions/club/files/"));
        assert!(!matches(files, "/api/extensions/club/files/images/"));
        assert!(!matches(files, "/api/extensions/club/files//logo.svg"));
        assert!(!matches(files, "/api/extensions//files/logo.svg"));
        assert!(!matches(files, "/api/extensions/club/export.zip"));
    }

    #[test]
    fn the_files_of_extensions_are_public_but_not_the_packages() {
        let read = |method: Method, path: &str| {
            let request = Request::builder()
                .method(method)
                .uri(path)
                .body(Body::empty())
                .unwrap();
            is_public_read(&request)
        };
        assert!(read(
            Method::GET,
            "/api/extensions/club/files/images/logo.svg"
        ));
        assert!(read(
            Method::HEAD,
            "/api/extensions/club/files/logo.svg?v=1"
        ));
        assert!(read(Method::OPTIONS, "/api/extensions/club/files/logo.svg"));
        assert!(!read(Method::DELETE, "/api/extensions/club/files/logo.svg"));
        assert!(!read(Method::GET, "/api/extensions"));
        assert!(!read(Method::GET, "/api/extensions/club/export.zip"));
    }

    #[test]
    fn every_public_read_of_the_specification_is_a_public_read() {
        let spec = crate::openapi::specification();
        let mut missing = Vec::new();
        for (path, item) in spec["paths"].as_object().unwrap() {
            let Some(get) = item.get("get") else { continue };
            let description = get["description"].as_str().unwrap_or_default();
            if !description.trim_end().ends_with("Role: none.") {
                continue;
            }
            let listed = PUBLIC_READS.contains(&path.as_str());
            let excepted = NOT_PUBLIC_READS.iter().any(|(read, _)| read == path);
            assert!(!(listed && excepted), "{path} is listed and excepted");
            if !listed && !excepted {
                missing.push(path.clone());
            }
        }
        assert!(
            missing.is_empty(),
            "public but not in PUBLIC_READS: {missing:?}"
        );
        // The specification itself is not one of its operations.
        for read in PUBLIC_READS
            .iter()
            .filter(|read| **read != "/api/openapi.json")
        {
            let description = spec["paths"][*read]["get"]["description"].as_str();
            assert!(
                description.is_some_and(|text| text.trim_end().ends_with("Role: none.")),
                "{read} is in PUBLIC_READS but not a public read of the specification"
            );
        }
    }

    #[test]
    fn track_logos_are_public_but_not_the_track_profiles() {
        let read = |method: Method, path: &str| {
            let request = Request::builder()
                .method(method)
                .uri(path)
                .body(Body::empty())
                .unwrap();
            is_public_read(&request)
        };
        assert!(read(Method::GET, "/api/tracks/home/logo"));
        assert!(read(Method::HEAD, "/api/tracks/home%20track/logo"));
        assert!(!read(Method::PUT, "/api/tracks/home/logo"));
        assert!(!read(Method::DELETE, "/api/tracks/home/logo"));
        assert!(!read(Method::GET, "/api/tracks/home"));
        assert!(!read(Method::GET, "/api/tracks/home/export.json"));
    }

    #[test]
    fn the_logo_for_printouts_is_public_but_not_changing_it() {
        let read = |method: Method, path: &str| {
            let request = Request::builder()
                .method(method)
                .uri(path)
                .body(Body::empty())
                .unwrap();
            is_public_read(&request)
        };
        assert!(read(Method::GET, "/api/settings/print"));
        assert!(read(Method::GET, "/api/print-logo?v=1"));
        assert!(!read(Method::PUT, "/api/print-logo"));
        assert!(!read(Method::DELETE, "/api/print-logo"));
    }

    #[test]
    fn certificate_designs_and_their_choice_are_public_but_not_choosing() {
        let read = |method: Method, path: &str| {
            let request = Request::builder()
                .method(method)
                .uri(path)
                .body(Body::empty())
                .unwrap();
            is_public_read(&request)
        };
        assert!(read(Method::GET, "/api/certificate-designs"));
        assert!(read(Method::GET, "/api/certificate-designs/club/frame"));
        assert!(read(Method::GET, "/api/settings/certificates"));
        assert!(!read(Method::PUT, "/api/settings/certificates"));
        assert!(!read(Method::POST, "/api/certificate-designs"));
        assert!(!read(Method::PUT, "/api/certificate-designs/club/frame"));
        let file = "/api/certificate-designs/club/frame/files/images/frame.svg";
        assert!(!read(Method::GET, file));
        assert!(!read(Method::PUT, file));
        assert!(!read(Method::DELETE, file));
    }

    #[test]
    fn layouts_and_the_views_of_displays_are_public_but_not_changing_them() {
        let read = |method: Method, path: &str| {
            let request = Request::builder()
                .method(method)
                .uri(path)
                .body(Body::empty())
                .unwrap();
            is_public_read(&request)
        };
        assert!(read(Method::GET, "/api/layouts"));
        assert!(read(Method::GET, "/api/layouts/club/tv"));
        assert!(read(Method::GET, "/api/views"));
        assert!(!read(Method::POST, "/api/layouts"));
        assert!(!read(Method::PUT, "/api/layouts/club/tv"));
        assert!(!read(Method::PUT, "/api/extensions/club/parts/tv/enabled"));
        assert!(!read(Method::PUT, "/api/extensions/club/approval"));
        let file = "/api/layouts/club/tv/files/images/sponsor.png";
        assert!(!read(Method::GET, file));
        assert!(!read(Method::PUT, file));
        assert!(!read(Method::DELETE, file));
    }

    #[test]
    fn statistics_are_public() {
        let read = |path: &str| {
            let request = Request::builder()
                .method(Method::GET)
                .uri(path)
                .body(Body::empty())
                .unwrap();
            is_public_read(&request)
        };
        assert!(read("/api/statistics?track=home"));
        assert!(read("/api/statistics/activity?period=this_month"));
        assert!(read("/api/statistics/drivers/7"));
        assert!(read("/api/statistics/cars/3"));
        assert!(read("/api/statistics/teams/4"));
        assert!(read("/api/statistics/duel?first=1&second=2"));
        assert!(!read("/api/statistics/drivers"));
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

    #[test]
    fn web_addresses_are_kept_as_browsers_send_them() {
        for (text, origin) in [
            ("http://overlay.local:3000", "http://overlay.local:3000"),
            ("HTTP://Overlay.Local:3000/", "http://overlay.local:3000"),
            ("https://example.org:443", "https://example.org"),
            ("http://example.org:80", "http://example.org"),
            ("http://192.168.1.20:8080", "http://192.168.1.20:8080"),
            ("http://[::1]:3000", "http://[::1]:3000"),
            ("  https://tablet  ", "https://tablet"),
        ] {
            assert_eq!(normalize_origin(text).as_deref(), Some(origin), "{text}");
        }
        for text in [
            "",
            "overlay.local:3000",
            "ftp://overlay.local",
            "http://",
            "http://overlay.local/page",
            "http://overlay.local:3000/x",
            "http://overlay.local?x=1",
            "http://user@overlay.local",
            "http://overlay.local:0",
            "http://overlay.local:70000",
            "http://overlay.local:30a",
            "http://-bad",
            "http://[]:3000",
            "http://*",
            "null",
        ] {
            assert_eq!(normalize_origin(text), None, "{text}");
        }
    }

    async fn call(
        router: &Router,
        method: Method,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<Value>,
    ) -> (StatusCode, HeaderMap, Value) {
        let mut request = test_support::request(method, path, Login::None);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let body = match body {
            Some(body) => {
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        let reply = test_support::send(router, request.body(body).unwrap()).await;
        let json = serde_json::from_slice(&reply.bytes).unwrap_or(Value::Null);
        (reply.status, reply.headers, json)
    }

    #[tokio::test]
    async fn administrators_allow_web_addresses_by_login_only() {
        let (auth, admin) = auth();
        let token = auth
            .create_token(Some(&admin), "overlay", slotpilot_store::Role::Admin, None)
            .unwrap()
            .secret;
        let router = router_with(auth);
        let cookie = format!("{SESSION_COOKIE}={admin}");
        let bearer = format!("Bearer {token}");

        let (status, _, json) = call(
            &router,
            Method::GET,
            "/api/settings/cors",
            &[("cookie", &cookie)],
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json, json!({"origins": []}));

        let wanted = json!({"origins": [
            "HTTP://Overlay.Local:3000/",
            "http://overlay.local:3000",
            "https://tablet:443",
        ]});
        let (status, _, json) = call(
            &router,
            Method::PUT,
            "/api/settings/cors",
            &[("cookie", &cookie)],
            Some(wanted),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            json,
            json!({"origins": ["http://overlay.local:3000", "https://tablet"]})
        );

        let (status, _, json) = call(
            &router,
            Method::PUT,
            "/api/settings/cors",
            &[("cookie", &cookie)],
            Some(json!({"origins": ["http://overlay.local/page"]})),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(test_support::code_of(&json), "invalid_origin");
        let many: Vec<String> = (0..=MAX_ORIGINS)
            .map(|n| format!("http://host{n}.local"))
            .collect();
        let (status, _, json) = call(
            &router,
            Method::PUT,
            "/api/settings/cors",
            &[("cookie", &cookie)],
            Some(json!({ "origins": many })),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(test_support::code_of(&json), "invalid_origin");

        // Not with a token, so that a token cannot widen where it is used.
        for method in [Method::GET, Method::PUT] {
            let body = (method == Method::PUT).then(|| json!({"origins": []}));
            let (status, _, json) = call(
                &router,
                method,
                "/api/settings/cors",
                &[("authorization", &bearer)],
                body,
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN);
            assert_eq!(test_support::code_of(&json), "login_only");
        }
        let (status, _, json) = call(
            &router,
            Method::GET,
            "/api/settings/cors",
            &[("cookie", &cookie)],
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["origins"].as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn pages_from_allowed_web_addresses_may_call_everything_without_cookies() {
        let (auth, admin) = auth();
        auth.set_cors_origins(Some(&admin), &[ORIGIN.to_owned()])
            .unwrap();
        let router = router_with(auth);

        // Any endpoint, any method, the exact origin and never credentials.
        let (_, headers, _) = call(
            &router,
            Method::GET,
            "/api/users",
            &[("origin", ORIGIN)],
            None,
        )
        .await;
        assert_eq!(allowed_origin(&headers), Some(ORIGIN));
        assert!(!headers.contains_key(header::ACCESS_CONTROL_ALLOW_CREDENTIALS));
        let preflight = [
            ("origin", ORIGIN),
            ("access-control-request-method", "DELETE"),
            (
                "access-control-request-headers",
                "authorization,content-type",
            ),
        ];
        let (status, headers, _) = call(
            &router,
            Method::OPTIONS,
            "/api/presets/tv",
            &preflight,
            None,
        )
        .await;
        assert!(status.is_success());
        assert_eq!(allowed_origin(&headers), Some(ORIGIN));
        let methods = headers[header::ACCESS_CONTROL_ALLOW_METHODS]
            .to_str()
            .unwrap();
        assert!(
            methods.contains("DELETE") && methods.contains("POST"),
            "{methods}"
        );
        // The token header named one by one: browsers never read `*` as
        // allowing `Authorization`.
        let allowed: Vec<String> = headers[header::ACCESS_CONTROL_ALLOW_HEADERS]
            .to_str()
            .unwrap()
            .split(',')
            .map(|name| name.trim().to_ascii_lowercase())
            .collect();
        assert!(
            allowed.iter().any(|name| name == "authorization")
                && allowed.iter().any(|name| name == "content-type"),
            "{allowed:?}"
        );
        assert!(!headers.contains_key(header::ACCESS_CONTROL_ALLOW_CREDENTIALS));
        // Public data too, for that page with its own origin.
        let (_, headers, _) = call(
            &router,
            Method::GET,
            "/api/results",
            &[("origin", ORIGIN)],
            None,
        )
        .await;
        assert_eq!(allowed_origin(&headers), Some(ORIGIN));

        // The login cookie still counts only from this service's pages.
        let cookie = format!("{SESSION_COOKIE}={admin}");
        let (status, _, json) = call(
            &router,
            Method::PUT,
            "/api/settings/cors",
            &[("origin", ORIGIN), ("cookie", &cookie)],
            Some(json!({"origins": []})),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(test_support::code_of(&json), "forbidden");

        // Other web addresses stay where they were.
        let other = "http://elsewhere.example";
        let (_, headers, _) = call(
            &router,
            Method::GET,
            "/api/users",
            &[("origin", other)],
            None,
        )
        .await;
        assert_eq!(allowed_origin(&headers), None);
        let (_, headers, _) = call(
            &router,
            Method::GET,
            "/api/results",
            &[("origin", other)],
            None,
        )
        .await;
        assert_eq!(allowed_origin(&headers), Some("*"));
    }
}
