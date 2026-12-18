//! Every error answer of the API is a problem (`application/problem+json`,
//! see `api::Problem` and `api::ErrorCode`). Handlers answer their own
//! errors with `ApiError`, and take JSON bodies as
//! `Result<Json<T>, JsonRejection>` so that a wrong body is `bad_request`
//! (or `too_large`). What axum answers on its own before a handler runs
//! comes as plain text or without a body: a path or query parameter that
//! does not parse, a form that is none, a body over the route's limit, an
//! unknown endpoint or a method the endpoint does not take. `json` turns
//! every error answer under `/api/` that is no problem yet into the
//! problem with the code for its status.

use axum::Router;
use axum::extract::Request;
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};

use crate::api::{ApiError, ErrorCode, PROBLEM_JSON};
use crate::openapi::DOCS_PATH;

/// `router` with every error answer of the API as a problem.
pub fn json(router: Router) -> Router {
    router.layer(middleware::from_fn(answer_in_json))
}

/// Whether `path` belongs to the API, apart from Swagger UI's files.
fn is_api(path: &str) -> bool {
    let api = path == "/api" || path.starts_with("/api/");
    let docs = path == DOCS_PATH || path.starts_with(&format!("{DOCS_PATH}/"));
    api && !docs
}

fn is_problem(response: &Response) -> bool {
    response
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|value| value == PROBLEM_JSON)
}

/// The code for an error answer of axum's own.
fn code_for(status: StatusCode) -> ErrorCode {
    match status {
        StatusCode::NOT_FOUND => ErrorCode::NotFound,
        StatusCode::METHOD_NOT_ALLOWED => ErrorCode::MethodNotAllowed,
        StatusCode::PAYLOAD_TOO_LARGE => ErrorCode::TooLarge,
        status if status.is_server_error() => ErrorCode::Internal,
        _ => ErrorCode::BadRequest,
    }
}

async fn answer_in_json(request: Request, next: Next) -> Response {
    let api = is_api(request.uri().path());
    let response = next.run(request).await;
    if !api || !(response.status().is_client_error() || response.status().is_server_error()) {
        return response;
    }
    if is_problem(&response) {
        return response;
    }
    let allow: Option<HeaderValue> = response.headers().get(header::ALLOW).cloned();
    let mut answer = ApiError::Code(code_for(response.status())).into_response();
    if let Some(allow) = allow {
        answer.headers_mut().insert(header::ALLOW, allow);
    }
    answer
}

#[cfg(test)]
mod tests {
    use axum::body::{Body, Bytes};
    use axum::extract::{DefaultBodyLimit, Path, Query};
    use axum::http::Method;
    use axum::routing::{get, post};
    use tower::ServiceExt;

    use super::*;
    use crate::test_support;

    #[derive(serde::Deserialize)]
    struct Page {
        #[allow(dead_code)]
        page: u32,
    }

    /// Routes that leave errors to axum, and the UI with its fallback, as
    /// `main` puts them together.
    fn service(ui: &std::path::Path) -> Router {
        let api = Router::new()
            .route(
                "/api/things/{id}",
                get(|Path(_): Path<i64>| async { "thing" }),
            )
            .route(
                "/api/things",
                get(|Query(_): Query<Page>| async { "things" }),
            )
            .route(
                "/api/upload",
                post(|_: Bytes| async { StatusCode::NO_CONTENT }).layer(DefaultBodyLimit::max(4)),
            )
            .route(
                "/api/refused",
                get(|| async { ApiError::Code(ErrorCode::NoRun) }),
            );
        json(api.merge(crate::ui::router::<crate::ui::BuiltUi>(
            crate::assets::Source::Dir(ui.to_owned()),
        )))
    }

    async fn send(
        router: Router,
        method: Method,
        path: &str,
        body: &str,
    ) -> (StatusCode, Response) {
        let response = router
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .body(Body::from(body.to_owned()))
                    .unwrap(),
            )
            .await
            .unwrap();
        (response.status(), response)
    }

    async fn reply_of(response: Response) -> test_support::Reply {
        test_support::Reply {
            status: response.status(),
            headers: response.headers().clone(),
            bytes: test_support::body_bytes(response.into_body()).await,
        }
    }

    #[tokio::test]
    async fn errors_of_axum_come_as_problems() {
        let ui = tempfile::tempdir().unwrap();
        std::fs::write(ui.path().join("index.html"), "<title>SlotPilot</title>").unwrap();
        for (method, path, body, status, code) in [
            (
                Method::GET,
                "/api/things/abc",
                "",
                StatusCode::BAD_REQUEST,
                ErrorCode::BadRequest,
            ),
            (
                Method::GET,
                "/api/things?page=x",
                "",
                StatusCode::BAD_REQUEST,
                ErrorCode::BadRequest,
            ),
            (
                Method::POST,
                "/api/upload",
                "too large",
                StatusCode::PAYLOAD_TOO_LARGE,
                ErrorCode::TooLarge,
            ),
            (
                Method::GET,
                "/api/nothing",
                "",
                StatusCode::NOT_FOUND,
                ErrorCode::NotFound,
            ),
            (
                Method::POST,
                "/api/nothing/here",
                "",
                StatusCode::NOT_FOUND,
                ErrorCode::NotFound,
            ),
            (
                Method::GET,
                "/api",
                "",
                StatusCode::NOT_FOUND,
                ErrorCode::NotFound,
            ),
            (
                Method::DELETE,
                "/api/things",
                "",
                StatusCode::METHOD_NOT_ALLOWED,
                ErrorCode::MethodNotAllowed,
            ),
            (
                Method::GET,
                "/api/refused",
                "",
                StatusCode::NOT_FOUND,
                ErrorCode::NoRun,
            ),
        ] {
            let (actual, response) = send(service(ui.path()), method, path, body).await;
            assert_eq!(actual, status, "{path}");
            if status == StatusCode::METHOD_NOT_ALLOWED {
                assert_eq!(response.headers()[header::ALLOW], "GET,HEAD", "{path}");
            }
            let reply = reply_of(response).await;
            test_support::assert_problem(&reply, code);
            assert_eq!(reply.json(), test_support::problem(code), "{path}");
        }
    }

    #[tokio::test]
    async fn path_parameters_of_the_api_that_do_not_parse_are_bad_requests() {
        let auth = crate::auth::Auth::new(slotpilot_store::Database::open_in_memory().unwrap());
        let (api, _) = crate::api::router(auth).split_for_parts();
        let (status, response) = send(json(api), Method::DELETE, "/api/users/abc", "").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        test_support::assert_problem(&reply_of(response).await, ErrorCode::BadRequest);
    }

    #[tokio::test]
    async fn other_answers_stay_as_they_are() {
        let ui = tempfile::tempdir().unwrap();
        std::fs::write(ui.path().join("index.html"), "<title>SlotPilot</title>").unwrap();
        let (status, _) = send(service(ui.path()), Method::POST, "/api/upload", "ok").await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, response) = send(service(ui.path()), Method::GET, "/nothing.js", "").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(!is_problem(&response));
        let (status, response) = send(service(ui.path()), Method::GET, "/results", "").await;
        assert_eq!(status, StatusCode::OK);
        let page = test_support::body_bytes(response.into_body()).await;
        assert_eq!(&page[..], b"<title>SlotPilot</title>");
        assert!(is_api("/api/results") && !is_api("/api/docs/x.js") && !is_api("/apix"));
    }
}
