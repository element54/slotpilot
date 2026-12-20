//! What tests of the HTTP API share: requests as the service's own pages
//! send them, and reading the answers, refusals (problems) among them.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::request::Builder;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::api::{ERRORS_URL, ErrorCode, PROBLEM_JSON, SESSION_COOKIE};

/// The address the test service answers at, as the `Host` of requests.
pub const HOST: &str = "track.local:8080";

/// The origin of the service's own pages.
pub const ORIGIN: &str = "http://track.local:8080";

/// How a test request logs in.
#[derive(Debug, Clone, Copy)]
pub enum Login<'a> {
    None,
    /// A session token in the session cookie, as a browser sends it.
    Cookie(&'a str),
    /// An API token as `Authorization: Bearer`, as programs send it.
    Bearer(&'a str),
}

impl<'a> From<Option<&'a str>> for Login<'a> {
    /// A session cookie with the token, if any.
    fn from(token: Option<&'a str>) -> Self {
        token.map_or(Login::None, Login::Cookie)
    }
}

/// A request to `path` with the service's `Host` and `login`; add headers
/// and the body.
pub fn request<'a>(method: Method, path: &str, login: impl Into<Login<'a>>) -> Builder {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, HOST);
    match login.into() {
        Login::None => request,
        Login::Cookie(token) => request.header(header::COOKIE, format!("{SESSION_COOKIE}={token}")),
        Login::Bearer(token) => request.header(header::AUTHORIZATION, format!("Bearer {token}")),
    }
}

/// A whole answer.
#[derive(Debug)]
pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub bytes: Bytes,
}

impl Reply {
    /// The body as JSON, `null` if it is empty.
    pub fn json(&self) -> Value {
        if self.bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&self.bytes).unwrap()
        }
    }
}

/// Sends `request` to `service` and reads the whole answer.
pub async fn send(service: &Router, request: Request<Body>) -> Reply {
    let response = service.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    Reply {
        status,
        headers,
        bytes: body_bytes(response.into_body()).await,
    }
}

/// Sends a request with `body` as JSON, if any, and gives the status and
/// the JSON answer (`null` if empty).
pub async fn call<'a>(
    service: &Router,
    method: Method,
    path: &str,
    login: impl Into<Login<'a>>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let request = request(method, path, login);
    let request = match body {
        Some(body) => request
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string())),
        None => request.body(Body::empty()),
    }
    .unwrap();
    let reply = send(service, request).await;
    (reply.status, reply.json())
}

/// All of `body`.
pub async fn body_bytes(body: Body) -> Bytes {
    axum::body::to_bytes(body, usize::MAX).await.unwrap()
}

/// The problem the service answers with `code` and no details.
pub fn problem(code: ErrorCode) -> Value {
    json!({
        "type": code.type_url(),
        "title": code.title(),
        "status": code.status().as_u16(),
        "detail": code.meaning(),
    })
}

/// `problem` of the code named, e.g. `bad_request`.
pub fn problem_named(code: &str) -> Value {
    problem(serde_json::from_value(json!(code)).unwrap())
}

/// The code of a problem, the part of its `type` after `ERRORS_URL#`, as
/// JSON; `null` if `body` is no problem.
pub fn code_of(body: &Value) -> Value {
    body["type"]
        .as_str()
        .and_then(|url| url.strip_prefix(ERRORS_URL))
        .and_then(|anchor| anchor.strip_prefix('#'))
        .map_or(Value::Null, |code| json!(code))
}

/// Asserts that `reply` refuses with `code`: its status, the media type of
/// a problem and the problem's `type`, `title`, `status` and a `detail`.
#[track_caller]
pub fn assert_problem(reply: &Reply, code: ErrorCode) {
    assert_eq!(reply.status, code.status(), "{reply:?}");
    assert_eq!(
        reply.headers[header::CONTENT_TYPE],
        PROBLEM_JSON,
        "{reply:?}"
    );
    let body = reply.json();
    assert_eq!(body["type"], code.type_url(), "{body}");
    assert_eq!(body["title"], code.title(), "{body}");
    assert_eq!(body["status"], code.status().as_u16(), "{body}");
    assert!(
        body["detail"]
            .as_str()
            .is_some_and(|detail| !detail.is_empty()),
        "{body}"
    );
}

/// A body of `size` bytes of `byte`, made only as it is read and sent
/// without a `Content-Length`, and how many of its bytes were read so far.
pub fn watched_body(size: usize, byte: u8) -> (Body, Arc<AtomicUsize>) {
    const CHUNK: usize = 64 * 1024;
    let read = Arc::new(AtomicUsize::new(0));
    let counted = read.clone();
    let chunks = (0..size.div_ceil(CHUNK)).map(move |n| {
        let len = CHUNK.min(size - n * CHUNK);
        counted.fetch_add(len, Ordering::SeqCst);
        Ok::<_, std::io::Error>(Bytes::from(vec![byte; len]))
    });
    (Body::from_stream(futures_util::stream::iter(chunks)), read)
}

/// Asserts that `service` refuses a request with a large body that is no
/// valid one of any kind (3 MiB of `[`) with `code` before it reads any of
/// the body: whoever may not send it cannot make the service take it in.
pub async fn assert_refused_unread<'a>(
    service: &Router,
    method: Method,
    path: &str,
    login: impl Into<Login<'a>>,
    content_type: &str,
    code: ErrorCode,
) {
    let (body, read) = watched_body(3 * 1024 * 1024, b'[');
    let request = request(method, path, login)
        .header(header::CONTENT_TYPE, content_type)
        .body(body)
        .unwrap();
    let reply = send(service, request).await;
    assert_problem(&reply, code);
    assert_eq!(read.load(Ordering::SeqCst), 0, "{path}: the body was read");
}

#[cfg(test)]
mod tests {
    use axum::Json;
    use axum::routing::any;
    use serde_json::json;

    use super::*;

    /// Echoes what a request brought.
    fn echo() -> Router {
        Router::new().route(
            "/echo",
            any(
                |method: Method, headers: HeaderMap, body: Bytes| async move {
                    let header = |name| {
                        headers.get(name).map(|value: &axum::http::HeaderValue| {
                            value.to_str().unwrap().to_owned()
                        })
                    };
                    Json(json!({
                        "method": method.as_str(),
                        "host": header(header::HOST),
                        "cookie": header(header::COOKIE),
                        "authorization": header(header::AUTHORIZATION),
                        "content_type": header(header::CONTENT_TYPE),
                        "body": String::from_utf8(body.to_vec()).unwrap(),
                    }))
                },
            ),
        )
    }

    #[tokio::test]
    async fn calls_carry_the_host_the_login_and_a_json_body() {
        let (status, echoed) = call(
            &echo(),
            Method::PUT,
            "/echo",
            Some("abc"),
            Some(json!({"a": 1})),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(echoed["method"], "PUT");
        assert_eq!(echoed["host"], HOST);
        assert_eq!(echoed["cookie"], format!("{SESSION_COOKIE}=abc"));
        assert_eq!(echoed["authorization"], Value::Null);
        assert_eq!(echoed["content_type"], "application/json");
        assert_eq!(echoed["body"], r#"{"a":1}"#);
    }

    #[tokio::test]
    async fn a_bearer_token_goes_in_the_authorization_header() {
        let (_, echoed) = call(&echo(), Method::GET, "/echo", Login::Bearer("sp_x"), None).await;
        assert_eq!(echoed["authorization"], "Bearer sp_x");
        assert_eq!(echoed["cookie"], Value::Null);
        assert_eq!(echoed["content_type"], Value::Null);
        assert_eq!(echoed["body"], "");
    }

    #[tokio::test]
    async fn a_watched_body_counts_what_was_read() {
        let (body, read) = watched_body(100_000, b'x');
        assert_eq!(read.load(Ordering::SeqCst), 0);
        let bytes = body_bytes(body).await;
        assert_eq!(bytes.len(), 100_000);
        assert!(bytes.iter().all(|&byte| byte == b'x'));
        assert_eq!(read.load(Ordering::SeqCst), 100_000);
    }

    #[tokio::test]
    async fn an_empty_answer_reads_as_null() {
        let (status, body) = call(&echo(), Method::GET, "/nothing", Login::None, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, Value::Null);
    }
}
