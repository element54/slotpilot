//! What previews of the race views show, public: `GET /api/preview/sample`
//! names the sample race's scenes (`sample.rs`), which a display plays for
//! itself over the WebSocket opened with `?replay=0`.

use axum::Json;
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode};
use crate::sample::{self, Scene};

pub fn router() -> OpenApiRouter {
    OpenApiRouter::new().routes(routes!(sample_race))
}

/// The sample race built into the service and its scenes.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PreviewSample)]
pub struct SampleDto {
    /// The result id a display replays it as: always 0, which no saved
    /// result has (`/ws?replay=0`).
    pub result: i64,
    /// How long its replay lasts with the winner screen, in ms.
    pub length_ms: u64,
    /// The moments worth showing, in the order the replay shows them:
    /// `start_lights`, `paused`, `racing` and `finished`.
    pub scenes: Vec<Scene>,
}

/// The sample race to preview race views with
///
/// A short race built into the service: four lanes with fuel, five-light
/// start lights, a pause, a time penalty and a refuelling stop, with invented
/// drivers and cars. A display plays it for itself over the WebSocket opened
/// with `?replay=0`, `at_ms` set to a scene's and `paused=true` to show that
/// moment. It is replayed like an imported result: the lane colours are the
/// replay's own, without a track logo, photos or melodies. It is no saved
/// result: `GET /api/results/0/replay` and the command `replay_start` answer
/// `unknown_result`.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/preview/sample",
    tag = "preview",
    operation_id = "getPreviewSample",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The sample race and its scenes", body = SampleDto))
)]
async fn sample_race() -> ApiResult<Json<SampleDto>> {
    let sample = tokio::task::spawn_blocking(|| SampleDto {
        result: sample::SAMPLE_RESULT,
        length_ms: sample::replay().length_ms(),
        scenes: sample::scenes(),
    })
    .await
    .map_err(|_| ApiError::Code(ErrorCode::Internal))?;
    Ok(Json(sample))
}

#[cfg(test)]
mod tests {
    use axum::http::{Method, StatusCode};
    use serde_json::json;

    use super::*;
    use crate::test_support;

    #[tokio::test]
    async fn names_the_scenes_of_the_sample_race_without_a_login() {
        let service = router().split_for_parts().0;
        let (status, body) =
            test_support::call(&service, Method::GET, "/api/preview/sample", None, None).await;
        assert_eq!(status, StatusCode::OK);
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/PreviewSample"}),
            &body,
        );
        assert_eq!(body["result"], 0);
        let scenes: Vec<&str> = body["scenes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|scene| scene["scene"].as_str().unwrap())
            .collect();
        assert_eq!(scenes, ["start_lights", "paused", "racing", "finished"]);
        let length = body["length_ms"].as_u64().unwrap();
        assert!(
            body["scenes"]
                .as_array()
                .unwrap()
                .iter()
                .all(|scene| scene["at_ms"].as_u64().unwrap() <= length)
        );
    }
}
