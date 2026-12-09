//! Compressed HTTP answers (gzip or Brotli, as the browser accepts) for the
//! UI and the API. The WebSocket stays out: the upgrade must pass as it is.

use axum::Router;
use tower_http::compression::predicate::{NotForContentType, Predicate};
use tower_http::compression::{CompressionLayer, CompressionLevel, DefaultPredicate};

/// A level that shrinks text well yet stays quick enough on a Raspberry Pi
/// for answers made anew on every request.
const LEVEL: i32 = 4;

/// `router` with compressed answers. Like the default, small answers,
/// images (but SVG) and event streams are sent as they are; so are ZIP
/// files, the backup, which are compressed already.
pub fn compressed<S: Clone + Send + Sync + 'static>(router: Router<S>) -> Router<S> {
    let predicate = DefaultPredicate::new().and(NotForContentType::const_new("application/zip"));
    router.layer(
        CompressionLayer::new()
            .quality(CompressionLevel::Precise(LEVEL))
            .compress_when(predicate),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{HeaderMap, Request, header};
    use axum::routing::get;
    use tower::ServiceExt;

    const TEXT: &str = "SlotPilot race views share one page around them. ";

    fn router() -> Router {
        let long = TEXT.repeat(40);
        let text = move || {
            let long = long.clone();
            async move { ([(header::CONTENT_TYPE, "text/javascript")], long) }
        };
        let zip = || async { ([(header::CONTENT_TYPE, "application/zip")], TEXT.repeat(40)) };
        let small = || async { ([(header::CONTENT_TYPE, "application/json")], "{}") };
        compressed(
            Router::new()
                .route("/text", get(text))
                .route("/backup", get(zip))
                .route("/small", get(small)),
        )
    }

    async fn headers(path: &str, accept: Option<&str>) -> HeaderMap {
        let mut request = Request::get(path);
        if let Some(accept) = accept {
            request = request.header(header::ACCEPT_ENCODING, accept);
        }
        let response = router()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        response.headers().clone()
    }

    #[tokio::test]
    async fn compresses_text_as_the_browser_accepts() {
        let gzip = headers("/text", Some("gzip")).await;
        assert_eq!(gzip[header::CONTENT_ENCODING], "gzip");
        assert_eq!(gzip[header::VARY], "accept-encoding");
        let brotli = headers("/text", Some("gzip, deflate, br")).await;
        assert_eq!(brotli[header::CONTENT_ENCODING], "br");
    }

    #[tokio::test]
    async fn sends_text_as_it_is_without_accept_encoding() {
        assert!(
            !headers("/text", None)
                .await
                .contains_key(header::CONTENT_ENCODING)
        );
    }

    #[tokio::test]
    async fn leaves_zip_files_and_small_answers_alone() {
        let zip = headers("/backup", Some("gzip, br")).await;
        assert!(!zip.contains_key(header::CONTENT_ENCODING));
        let small = headers("/small", Some("gzip, br")).await;
        assert!(!small.contains_key(header::CONTENT_ENCODING));
    }
}
