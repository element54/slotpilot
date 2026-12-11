//! QR codes for the links of race views and presets, so a phone or tablet
//! opens a view by scanning the screen of race control. Drawn here as SVG,
//! without any online service: `GET /api/qr?text=…`, public.

use axum::extract::Query;
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use qrcode::render::svg;
use qrcode::{EcLevel, QrCode};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ErrorCode};

/// The longest text encoded, in bytes; links of views are much shorter.
const MAX_TEXT_BYTES: usize = 1_000;

pub fn router() -> OpenApiRouter {
    OpenApiRouter::new().routes(routes!(qr))
}

/// `text` as a QR code in SVG: black on white with a quiet zone, as
/// scanners expect, whatever the theme of the page.
pub fn qr_svg(text: &str) -> Option<String> {
    if text.is_empty() || text.len() > MAX_TEXT_BYTES {
        return None;
    }
    let code = QrCode::with_error_correction_level(text, EcLevel::M).ok()?;
    Some(
        code.render::<svg::Color<'_>>()
            .min_dimensions(240, 240)
            .dark_color(svg::Color("#000000"))
            .light_color(svg::Color("#ffffff"))
            .quiet_zone(true)
            .build(),
    )
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct QrQuery {
    /// What to encode, e.g. the link of a race view: 1 to 1000 bytes.
    text: String,
}

/// A QR code
///
/// The text as a QR code in SVG, black on white with a quiet zone, so a
/// phone opens a race view by scanning the screen; made by the service,
/// without any online service.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/qr",
    tag = "presets",
    operation_id = "getQrCode",
    extensions(("x-stability" = json!("stable"))),
    params(QrQuery),
    responses(
        (status = OK, description = "The QR code", content_type = "image/svg+xml", body = String),
        (status = BAD_REQUEST, description = "No text, or one too long (`bad_request`)"),
    )
)]
async fn qr(query: Result<Query<QrQuery>, axum::extract::rejection::QueryRejection>) -> Response {
    let svg = query.ok().and_then(|Query(query)| qr_svg(&query.text));
    match svg {
        Some(svg) => (
            [
                (
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("image/svg+xml"),
                ),
                (
                    header::CACHE_CONTROL,
                    HeaderValue::from_static("public, max-age=86400"),
                ),
            ],
            svg,
        )
            .into_response(),
        None => ApiError::Code(ErrorCode::BadRequest).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::extract::Request;
    use axum::http::StatusCode;
    use tower::ServiceExt;

    use super::*;

    fn router() -> axum::Router {
        super::router().split_for_parts().0
    }

    #[test]
    fn a_link_becomes_an_svg_qr_code() {
        let svg = qr_svg("http://192.168.1.20:8080/preset/tv").unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("#000000"));
    }

    #[test]
    fn empty_and_huge_texts_are_refused() {
        assert_eq!(qr_svg(""), None);
        assert_eq!(qr_svg(&"x".repeat(MAX_TEXT_BYTES + 1)), None);
    }

    #[tokio::test]
    async fn the_endpoint_serves_svg() {
        let response = router()
            .oneshot(
                Request::get("/api/qr?text=http%3A%2F%2Ftrack.local%2F%3Fview%3Dtv")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            HeaderValue::from_static("image/svg+xml")
        );
        let response = router()
            .oneshot(Request::get("/api/qr").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
}
