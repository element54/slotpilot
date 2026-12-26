//! Speech for the displays, public because displays need no login:
//!
//! - `GET /api/speech?lang=de&voice=…&text=…`: the text spoken as WAV;
//!   `voice` is optional and falls back to the language's default; with
//!   `once=1` the text is said once (e.g. it holds a lap time) and stays
//!   out of the cache;
//! - `GET /api/speech/voices`: the voices that can speak now.
//!
//! `Api` in `ui/src/lib/api/client.ts` calls it (types in
//! `ui/src/lib/api/speech.ts`).

use axum::Json;
use axum::extract::{Query, State};
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode};
use crate::speech::{Keep, Speech, SpeechError};
use crate::speech_engine::Voice;

pub fn router(speech: Speech) -> OpenApiRouter {
    routes().with_state(speech)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<Speech> {
    OpenApiRouter::new()
        .routes(routes!(speak))
        .routes(routes!(voices))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct SpeakQuery {
    /// The language, a code such as `de`.
    lang: String,
    /// The voice's id; the language's default if left out or empty.
    #[serde(default)]
    voice: Option<String>,
    /// What to say, at most 200 characters.
    text: String,
    /// `1`: said once (e.g. it holds a lap time), not worth caching.
    #[serde(default)]
    once: Option<String>,
}

/// The voices that can speak now.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Voices)]
struct VoicesDto {
    voices: Vec<Voice>,
}

fn speech_error(error: SpeechError) -> ApiError {
    ApiError::Code(match error {
        SpeechError::BadLanguage | SpeechError::EmptyText => ErrorCode::BadRequest,
        SpeechError::TooLong => ErrorCode::TextTooLong,
        SpeechError::Unavailable => ErrorCode::SpeechUnavailable,
        SpeechError::Busy | SpeechError::Interrupted => ErrorCode::SpeechBusy,
        SpeechError::Failed(failure) => {
            tracing::error!("speech synthesis failed: {}", failure.message);
            ErrorCode::Internal
        }
    })
}

/// Speak a text
///
/// The text spoken by the service (Piper or eSpeak NG) as WAV, for the
/// displays. The same address gives the same speech until voices change.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/speech",
    tag = "speech",
    operation_id = "speak",
    extensions(("x-stability" = json!("experimental"))),
    params(SpeakQuery),
    responses(
        (status = OK, description = "The speech", content(("audio/wav"))),
        (status = BAD_REQUEST, description = "A parameter missing, no language code, or no \
                                              text (`bad_request`), or a text too long \
                                              (`text_too_long`)"),
        (status = SERVICE_UNAVAILABLE, description = "No engine speaks the language \
                                                      (`speech_unavailable`), or too many \
                                                      announcements wait (`speech_busy`)"),
    )
)]
async fn speak(
    State(speech): State<Speech>,
    query: Result<Query<SpeakQuery>, axum::extract::rejection::QueryRejection>,
) -> ApiResult<Response> {
    let Ok(Query(query)) = query else {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    };
    let result = tokio::task::spawn_blocking(move || {
        let voice = query.voice.as_deref().filter(|voice| !voice.is_empty());
        let keep = if query.once.as_deref() == Some("1") {
            Keep::Once
        } else {
            Keep::Cache
        };
        let path = speech
            .synthesize_as(&query.lang, voice, &query.text, keep)
            .map_err(speech_error)?;
        std::fs::read(path).map_err(|error| speech_error(SpeechError::Failed(error.into())))
    })
    .await;
    let wav = match result {
        Ok(wav) => wav?,
        Err(error) => {
            return Err(speech_error(SpeechError::Failed(
                std::io::Error::other(error).into(),
            )));
        }
    };
    Ok((
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("audio/wav")),
            // The same address gives the same speech until voices change.
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=3600"),
            ),
        ],
        wav,
    )
        .into_response())
}

/// The voices that can speak now
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/speech/voices",
    tag = "speech",
    operation_id = "listSpeechVoices",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The voices", body = VoicesDto))
)]
async fn voices(State(speech): State<Speech>) -> ApiResult<Json<VoicesDto>> {
    match tokio::task::spawn_blocking(move || speech.voices()).await {
        Ok(voices) => Ok(Json(VoicesDto { voices })),
        Err(error) => Err(speech_error(SpeechError::Failed(
            std::io::Error::other(error).into(),
        ))),
    }
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::extract::Request;
    use axum::http::StatusCode;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;
    use crate::speech::tests::{add_voice, speech};
    use crate::test_support;

    async fn get(service: &Router, uri: &str) -> (StatusCode, Option<String>, Vec<u8>) {
        let response = service
            .clone()
            .oneshot(Request::get(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .map(|value| value.to_str().unwrap().to_owned());
        let bytes = test_support::body_bytes(response.into_body())
            .await
            .to_vec();
        (status, content_type, bytes)
    }

    fn router(speech: Speech) -> Router {
        super::router(speech).split_for_parts().0
    }

    fn json_of(bytes: &[u8]) -> Value {
        serde_json::from_slice(bytes).unwrap()
    }

    #[tokio::test]
    async fn speech_is_served_as_wav_without_a_login() {
        let (speech, jobs, _folder) = speech(false, true);
        let service = router(speech);
        let (status, content_type, body) =
            get(&service, "/api/speech?lang=de&text=Start%21&voice=").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(content_type.as_deref(), Some("audio/wav"));
        assert_eq!(body, b"RIFF Start!");
        assert_eq!(jobs.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn speech_said_once_is_not_cached() {
        let (speech, _, folder) = speech(false, true);
        let service = router(speech.clone());
        let (status, _, body) =
            get(&service, "/api/speech?lang=de&text=Max%2C+4%2C32&once=1").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.starts_with(b"RIFF"));
        assert_eq!(speech.cache_size().files, 0);
        assert!(folder.path().join("speech-cache/once").is_dir());
        get(&service, "/api/speech?lang=de&text=Start%21").await;
        assert_eq!(speech.cache_size().files, 1);
    }

    #[tokio::test]
    async fn refused_speech_says_why() {
        let (speech_on, _, _folder) = speech(false, true);
        let service = router(speech_on);
        let long = "x".repeat(201);
        for (uri, status, code) in [
            (
                "/api/speech?lang=de".to_owned(),
                StatusCode::BAD_REQUEST,
                "bad_request",
            ),
            (
                "/api/speech?lang=DE&text=x".to_owned(),
                StatusCode::BAD_REQUEST,
                "bad_request",
            ),
            (
                format!("/api/speech?lang=de&text={long}"),
                StatusCode::BAD_REQUEST,
                "text_too_long",
            ),
        ] {
            let (actual, _, body) = get(&service, &uri).await;
            assert_eq!(actual, status, "{uri}");
            assert_eq!(json_of(&body), test_support::problem_named(code), "{uri}");
        }

        let (speech_off, _, _folder) = speech(false, false);
        let (status, _, body) = get(&router(speech_off), "/api/speech?lang=de&text=x").await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            json_of(&body),
            test_support::problem_named("speech_unavailable")
        );
    }

    #[tokio::test]
    async fn the_voices_are_listed() {
        let (speech, _, folder) = speech(true, true);
        add_voice(folder.path(), "de", "de_DE-thorsten-medium");
        let (status, _, body) = get(&router(speech), "/api/speech/voices").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            json_of(&body),
            json!({"voices": [
                {"id": "de_DE-thorsten-medium", "language": "de", "engine": "piper"},
                {"id": "espeak-ng", "language": null, "engine": "espeak-ng"},
            ]})
        );
    }

    #[tokio::test]
    async fn the_voices_match_the_specification() {
        let (speech, _, folder) = speech(true, true);
        add_voice(folder.path(), "de", "de_DE-thorsten-medium");
        let (_, _, body) = get(&router(speech), "/api/speech/voices").await;
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/Voices"}),
            &json_of(&body),
        );
    }
}
