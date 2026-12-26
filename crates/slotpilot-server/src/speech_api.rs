//! Speech for the displays, public because displays need no login:
//!
//! - `GET /api/speech?lang=de&entry=…&text=…`: the text spoken as WAV by
//!   this entry of the speech table, within the time the settings give it
//!   (15 s with `last=1`, for a display with nobody else to ask), or why
//!   not. Without `entry` it is spoken by `voice`, or by the first entry of
//!   the service that can, however long that takes. With `once=1` the text
//!   is said once (e.g. it holds a lap time) and stays out of the cache;
//! - `GET /api/speech/voices`: the voices that can speak now.
//!
//! `Api` in `ui/src/lib/api/client.ts` calls it (types in
//! `ui/src/lib/api/speech.ts`).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use axum::Json;
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode};
use crate::speech::{FailureReason, Keep, SpeechError};
use crate::speech_engine::Voice;
use crate::speech_queue::Caller;
use crate::speech_table::{Request, SpeechTable};

pub fn router(table: SpeechTable) -> OpenApiRouter {
    routes().with_state(table)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<SpeechTable> {
    OpenApiRouter::new()
        .routes(routes!(speak))
        .routes(routes!(voices))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct SpeakQuery {
    /// The language, a code such as `de`.
    lang: String,
    /// The id of the entry of the speech table to speak (`entries` in the
    /// status). It has as many seconds as the settings give it
    /// (`fallback_after_s`).
    #[serde(default)]
    entry: Option<String>,
    /// `1`: there is nobody to ask after this entry, so it has 15 seconds
    /// and is asked even if it failed lately.
    #[serde(default)]
    last: Option<String>,
    /// Without `entry`: the voice's id. If left out or empty, the first
    /// entry of the service that speaks the language does, else its default
    /// voice.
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
    let code = match error {
        SpeechError::BadLanguage | SpeechError::EmptyText => ErrorCode::BadRequest,
        SpeechError::TooLong => ErrorCode::TextTooLong,
        SpeechError::UnknownEntry => ErrorCode::UnknownSpeechEntry,
        SpeechError::Unavailable => ErrorCode::SpeechUnavailable,
        // Nobody gets the answer once the caller has gone.
        SpeechError::Busy | SpeechError::Interrupted | SpeechError::Gone { .. } => {
            ErrorCode::SpeechBusy
        }
        SpeechError::Failed(failure) => {
            if failure.reason != FailureReason::Paused {
                tracing::warn!("speech synthesis failed: {}", failure.message);
            }
            return ApiError::Code(ErrorCode::SpeechFailed).with_reason(failure.reason.name());
        }
    };
    ApiError::Code(code)
}

/// Tells that the display has gone when dropped: axum drops the handler with
/// it once the connection closes. After the answer that changes nothing.
struct Connected(Arc<Caller>);

impl Drop for Connected {
    fn drop(&mut self) {
        self.0.leave();
    }
}

/// The answer if `work` on a thread that may block did not come to its end.
fn internal(error: tokio::task::JoinError) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

/// Speak a text
///
/// The text spoken by the service (Piper or eSpeak NG) as WAV, for the
/// displays. With `entry` one entry of the speech table speaks, in the time
/// the speech settings give it, or the answer says why not and the display
/// asks the next one. After an entry failed three times in a row in a
/// language, the service has it say a short text of its own. If that fails
/// too, the entry is paused there and gives out only what it spoke before,
/// until such a text, tried once a minute, goes well.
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
        (status = NOT_FOUND, description = "No such entry of the service that is on \
                                            (`unknown_speech_entry`)"),
        (status = SERVICE_UNAVAILABLE, description = "Nobody speaks the language, or the \
                                                      entry does not, or only with the \
                                                      voice of one before it \
                                                      (`speech_unavailable`), too many \
                                                      announcements wait (`speech_busy`), or \
                                                      it was not spoken: too late, an error \
                                                      or the entry is paused \
                                                      (`speech_failed` with `reason` \
                                                      `timeout`, `error` or `paused`)"),
    )
)]
async fn speak(
    State(table): State<SpeechTable>,
    query: Result<Query<SpeakQuery>, axum::extract::rejection::QueryRejection>,
) -> ApiResult<Response> {
    // Waiting for a thread below is a part of the time.
    let asked = Instant::now();
    let Ok(Query(query)) = query else {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    };
    // What an entry or the default voice says changes with the table, which
    // the address does not name. The service has a cache of its own.
    let by_voice = given(&query.entry).is_none() && given(&query.voice).is_some();
    let cache_control = if by_voice {
        "public, max-age=3600"
    } else {
        "no-store"
    };
    let caller = Arc::new(Caller::default());
    let _connected = Connected(caller.clone());
    let wav = tokio::task::spawn_blocking(move || {
        let path = spoken(&table, &query, asked, &caller)?;
        std::fs::read(path).map_err(|error| SpeechError::Failed(error.into()))
    })
    .await
    .map_err(internal)?
    .map_err(speech_error)?;
    let headers = [
        (header::CONTENT_TYPE, "audio/wav"),
        (header::CACHE_CONTROL, cache_control),
    ];
    Ok((headers, wav).into_response())
}

/// A parameter unless it is left out or empty.
fn given(parameter: &Option<String>) -> Option<&str> {
    parameter.as_deref().filter(|value| !value.is_empty())
}

fn spoken(
    table: &SpeechTable,
    query: &SpeakQuery,
    asked: Instant,
    caller: &Caller,
) -> Result<PathBuf, SpeechError> {
    let keep = if query.once.as_deref() == Some("1") {
        Keep::Once
    } else {
        Keep::Cache
    };
    match given(&query.entry) {
        Some(entry) => table.speak(&Request {
            entry,
            language: &query.lang,
            text: &query.text,
            keep,
            last: query.last.as_deref() == Some("1"),
            asked,
            caller: Some(caller),
        }),
        None => {
            let voice = given(&query.voice);
            table.speak_in(&query.lang, voice, &query.text, keep, Some(caller))
        }
    }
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
async fn voices(State(table): State<SpeechTable>) -> ApiResult<Json<VoicesDto>> {
    let voices = tokio::task::spawn_blocking(move || table.speech().voices())
        .await
        .map_err(internal)?;
    Ok(Json(VoicesDto { voices }))
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream};
    use std::time::Duration;

    use axum::Router;
    use axum::body::Body;
    use axum::extract::Request;
    use axum::http::StatusCode;
    use serde_json::{Value, json};
    use slotpilot_core::LockExt;
    use tower::ServiceExt;

    use super::*;
    use crate::speech::Speech;
    use crate::speech::tests::{FakeRunner, add_voice, speech, step_speech, until};
    use crate::speech_engine::Engine;
    use crate::speech_table::tests::table;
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
        super::router(table(&speech).0).split_for_parts().0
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
    async fn an_entry_of_the_table_speaks_or_says_why_not() {
        let (speech, jobs, _folder) = speech(true, true);
        let service = router(speech);
        for (uri, code) in [
            (
                "/api/speech?lang=de&entry=parrot&text=x",
                "unknown_speech_entry",
            ),
            (
                "/api/speech?lang=de&entry=browser&text=x",
                "unknown_speech_entry",
            ),
            // Piper has no voice.
            (
                "/api/speech?lang=de&entry=piper&text=x",
                "speech_unavailable",
            ),
            ("/api/speech?lang=DE&entry=piper&text=x", "bad_request"),
        ] {
            let (_, _, body) = get(&service, uri).await;
            assert_eq!(json_of(&body), test_support::problem_named(code), "{uri}");
        }
        assert!(jobs.lock().unwrap().is_empty());
        let (status, content_type, body) =
            get(&service, "/api/speech?lang=de&entry=espeak-ng&text=x").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(content_type.as_deref(), Some("audio/wav"));
        assert_eq!(body, b"RIFF x");
    }

    #[tokio::test]
    async fn an_entry_that_fails_three_times_is_paused() {
        let folder = tempfile::tempdir().unwrap();
        let runner = FakeRunner {
            fail: true,
            ..FakeRunner::default()
        };
        let espeak = Some("/usr/bin/espeak-ng".into());
        let service = router(Speech::new(None, espeak, folder.path(), Box::new(runner)));
        let reason = async |query: &str| {
            let uri = format!("/api/speech?lang=de&text=x{query}");
            let (status, _, body) = get(&service, &uri).await;
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
            let body = json_of(&body);
            assert_eq!(test_support::code_of(&body), "speech_failed");
            body["reason"].as_str().unwrap().to_owned()
        };
        let mut reasons = Vec::new();
        // Without an entry it fails as well, but counts for none.
        for query in [
            "",
            "&entry=espeak-ng",
            "&entry=espeak-ng",
            "",
            "&entry=espeak-ng",
        ] {
            reasons.push(reason(query).await);
        }
        assert_eq!(reasons, ["error"; 5]);
        // The service now finds out by itself that it does not speak.
        let deadline = Instant::now() + Duration::from_secs(60);
        while reason("&entry=espeak-ng").await != "paused" {
            assert!(Instant::now() < deadline, "never paused");
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        assert_eq!(reason("&entry=espeak-ng&last=1").await, "error");
    }

    /// Asks eSpeak NG for `text` over a connection of its own.
    fn ask_over_tcp(addr: SocketAddr, text: &str) -> TcpStream {
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        let uri = format!("/api/speech?lang=de&entry=espeak-ng&once=1&text={text}");
        write!(
            stream,
            "GET {uri} HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        stream
    }

    /// The test's own thread blocks, the service runs on the others.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_closed_connection_stops_the_engine_for_the_next_text() {
        let (speech, steps, _folder) = step_speech(false, true);
        let (table, settings) = table(&speech);
        // So only the closed connection can stop the engine.
        settings.lock_or_recover().fallback_after_s = 600;
        let service = super::router(table).split_for_parts().0;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, service).await });

        let old = ask_over_tcp(addr, "old");
        // The engine runs, so the request was read to its end.
        let running = steps.next();
        assert_eq!(running.job.stdin, "old");
        let mut new = ask_over_tcp(addr, "new");
        until(|| speech.announcements(Engine::EspeakNg) == 2);
        assert!(!running.stop.is_set());
        drop(old);
        running.wait_until_stopped();
        let step = steps.next();
        assert_eq!(step.job.stdin, "new");
        step.succeed();
        let mut answer = String::new();
        new.read_to_string(&mut answer).unwrap();
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
        assert!(answer.ends_with("RIFF new"), "{answer}");
    }

    #[tokio::test]
    async fn browsers_keep_only_what_the_address_names_the_voice_of() {
        let (speech, _, _folder) = speech(false, true);
        let service = router(speech);
        for (query, kept) in [
            ("&voice=espeak-ng", true),
            ("&entry=espeak-ng", false),
            ("&entry=espeak-ng&voice=espeak-ng", false),
            ("", false),
        ] {
            let uri = format!("/api/speech?lang=de&text=x{query}");
            let request = Request::get(&uri).body(Body::empty()).unwrap();
            let response = service.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let expected = if kept {
                "public, max-age=3600"
            } else {
                "no-store"
            };
            assert_eq!(response.headers()[header::CACHE_CONTROL], expected, "{uri}");
        }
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
