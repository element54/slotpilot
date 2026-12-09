//! Speech for the displays, public because displays need no login:
//!
//! - `GET /api/speech?lang=de&voice=…&text=…`: the text spoken as WAV;
//!   `voice` is optional and falls back to the language's default; with
//!   `once=1` the text is said once (e.g. it holds a lap time) and stays
//!   out of the cache;
//! - `GET /api/speech/voices`: the voices that can speak now.
//!
//! `ui/src/lib/api.ts` mirrors it.

use axum::extract::{Query, State};
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::api::{ApiError, ApiResult, ErrorCode};
use crate::speech::{Keep, Speech, SpeechError, Voice};

pub fn router(speech: Speech) -> Router {
    Router::new()
        .route("/api/speech", get(speak))
        .route("/api/speech/voices", get(voices))
        .with_state(speech)
}

#[derive(Debug, Deserialize)]
struct SpeakQuery {
    lang: String,
    #[serde(default)]
    voice: Option<String>,
    text: String,
    /// `1`: said once, not worth caching.
    #[serde(default)]
    once: Option<String>,
}

#[derive(Debug, Serialize)]
struct VoicesDto {
    voices: Vec<Voice>,
}

fn speech_error(error: SpeechError) -> ApiError {
    ApiError::Code(match error {
        SpeechError::BadLanguage | SpeechError::EmptyText => ErrorCode::BadRequest,
        SpeechError::TooLong => ErrorCode::TextTooLong,
        SpeechError::Unavailable => ErrorCode::SpeechUnavailable,
        SpeechError::Busy => ErrorCode::SpeechBusy,
        SpeechError::Failed(error) => {
            tracing::error!("speech synthesis failed: {error}");
            ErrorCode::Internal
        }
    })
}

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
        std::fs::read(path).map_err(|error| speech_error(SpeechError::Failed(error)))
    })
    .await;
    let wav = match result {
        Ok(wav) => wav?,
        Err(error) => {
            return Err(speech_error(SpeechError::Failed(std::io::Error::other(
                error,
            ))));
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

async fn voices(State(speech): State<Speech>) -> ApiResult<Json<VoicesDto>> {
    match tokio::task::spawn_blocking(move || speech.voices()).await {
        Ok(voices) => Ok(Json(VoicesDto { voices })),
        Err(error) => Err(speech_error(SpeechError::Failed(std::io::Error::other(
            error,
        )))),
    }
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::extract::Request;
    use axum::http::StatusCode;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;
    use crate::speech::tests::{add_voice, speech};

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
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec();
        (status, content_type, bytes)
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
            assert_eq!(json_of(&body), json!({"error": code}), "{uri}");
        }

        let (speech_off, _, _folder) = speech(false, false);
        let (status, _, body) = get(&router(speech_off), "/api/speech?lang=de&text=x").await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(json_of(&body), json!({"error": "speech_unavailable"}));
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
}
