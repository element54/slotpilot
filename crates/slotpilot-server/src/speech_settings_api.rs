//! The speech settings of every display, for administrators:
//! `GET` and `PUT /api/settings/speech`. Who speaks (`output`: `auto`, the
//! service if it can, else the browser; `server`; `browser`; or `off`),
//! which race events none speaks (signal tones stay as each display has
//! them) and the voice of each language, a Piper model or eSpeak NG. The
//! service keeps them in the database and sends them to every browser in
//! the snapshot (`speech`); the displays follow them. `GET` also says which
//! engines were found. `ui/src/lib/api.ts` mirrors it.

use std::collections::{BTreeMap, BTreeSet};

use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::HeaderMap;
use axum::middleware;
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use slotpilot_store::{Role, SpeechOutput, SpeechSettings};

use crate::api::{ApiError, ApiResult, ErrorCode, same_origin_only, session_token};
use crate::app::App;
use crate::auth::Auth;
use crate::speech::{Speech, is_language};

/// The most race events that may be muted or short, and the longest name
/// of one.
const MAX_MUTED: usize = 64;
const MAX_KIND_CHARS: usize = 40;

#[derive(Clone)]
pub struct SpeechSettingsState {
    pub auth: Auth,
    pub app: App,
    pub speech: Speech,
}

pub fn router(state: SpeechSettingsState) -> Router {
    Router::new()
        .route("/api/settings/speech", get(settings).put(set_settings))
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The settings as sent: `muted` race event kinds such as `fastest_lap`,
/// `voices` by language code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SettingsBody {
    output: SpeechOutput,
    muted: BTreeSet<String>,
    short: BTreeSet<String>,
    voices: BTreeMap<String, String>,
}

/// Which engines were found on the service machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
struct Engines {
    piper: bool,
    espeak: bool,
}

#[derive(Debug, Serialize)]
struct SettingsDto {
    #[serde(flatten)]
    settings: SettingsBody,
    engines: Engines,
}

fn dto(settings: SpeechSettings, speech: &Speech) -> SettingsDto {
    let (piper, espeak) = speech.engines();
    SettingsDto {
        settings: SettingsBody {
            output: settings.output,
            muted: settings.muted,
            short: settings.short,
            voices: settings.voices,
        },
        engines: Engines { piper, espeak },
    }
}

/// Whether `kind` looks like the kind of a race event: lower case and `_`.
fn is_kind(kind: &str) -> bool {
    !kind.is_empty()
        && kind.len() <= MAX_KIND_CHARS
        && kind.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

/// Checks `body`: event kinds and languages well formed, and every voice
/// one that speaks its language now.
fn checked(body: SettingsBody, speech: &Speech) -> Result<SpeechSettings, ApiError> {
    if body.muted.len() > MAX_MUTED
        || body.short.len() > MAX_MUTED
        || !body
            .muted
            .iter()
            .chain(&body.short)
            .all(|kind| is_kind(kind))
        || !body.voices.keys().all(|language| is_language(language))
    {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    }
    let voices = speech.voices();
    for (language, id) in &body.voices {
        let speaks = voices.iter().any(|voice| {
            &voice.id == id && voice.language.as_deref().is_none_or(|l| l == language)
        });
        if !speaks {
            return Err(ApiError::Code(ErrorCode::UnknownVoice));
        }
    }
    Ok(SpeechSettings {
        output: body.output,
        muted: body.muted,
        short: body.short,
        voices: body.voices,
    })
}

/// Runs `work` where it may block, for administrators only.
async fn as_admin<T: Send + 'static>(
    state: &SpeechSettingsState,
    headers: &HeaderMap,
    work: impl FnOnce(&App, &Speech) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let auth = state.auth.clone();
    let app = state.app.clone();
    let speech = state.speech.clone();
    let token = session_token(headers);
    let result = tokio::task::spawn_blocking(move || {
        auth.require_role(token.as_deref(), Role::Admin)?;
        work(&app, &speech)
    })
    .await;
    result.unwrap_or_else(|error| {
        tracing::error!("{error}");
        Err(ApiError::Code(ErrorCode::Internal))
    })
}

async fn settings(
    State(state): State<SpeechSettingsState>,
    headers: HeaderMap,
) -> ApiResult<Json<SettingsDto>> {
    as_admin(&state, &headers, |app, speech| {
        Ok(Json(dto(app.speech_settings(), speech)))
    })
    .await
}

async fn set_settings(
    State(state): State<SpeechSettingsState>,
    headers: HeaderMap,
    body: Result<Json<SettingsBody>, JsonRejection>,
) -> ApiResult<Json<SettingsDto>> {
    let Json(body) = body?;
    as_admin(&state, &headers, move |app, speech| {
        let settings = checked(body, speech)?;
        app.set_speech_settings(settings.clone()).map_err(|error| {
            tracing::error!("cannot write the speech settings: {error}");
            ApiError::Code(ErrorCode::Internal)
        })?;
        Ok(Json(dto(settings, speech)))
    })
    .await
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::extract::Request;
    use axum::http::{Method, StatusCode, header};
    use serde_json::{Value, json};
    use slotpilot_store::Database;
    use tempfile::TempDir;
    use tower::ServiceExt;

    use super::*;
    use crate::api::SESSION_COOKIE;
    use crate::app::tests::{app, snapshot};
    use crate::speech::tests::{add_voice, speech};

    struct Fixture {
        service: Router,
        app: App,
        admin: String,
        race_control: String,
        _folders: (TempDir, TempDir),
    }

    /// With Piper (a German and an English voice) and eSpeak NG.
    fn fixture() -> Fixture {
        let (app, _events, app_folder) = app();
        let (speech, _jobs, speech_folder) = speech(true, true);
        add_voice(speech_folder.path(), "de", "de_DE-thorsten-medium");
        add_voice(speech_folder.path(), "de", "de_DE-kerstin-low");
        add_voice(speech_folder.path(), "en", "en_GB-alan-medium");
        let auth = Auth::new(Database::open_in_memory().unwrap());
        let admin = auth.setup("Anna", "anna-password").unwrap().token;
        auth.create_user(Some(&admin), "Bert", "bert-password", Role::RaceControl)
            .unwrap();
        let race_control = auth
            .login("Bert", "bert-password", "127.0.0.1".parse().unwrap())
            .unwrap()
            .token;
        Fixture {
            service: router(SpeechSettingsState {
                auth,
                app: app.clone(),
                speech,
            }),
            app,
            admin,
            race_control,
            _folders: (app_folder, speech_folder),
        }
    }

    impl Fixture {
        async fn call(
            &self,
            method: Method,
            token: Option<&str>,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            let mut request = Request::builder()
                .method(method)
                .uri("/api/settings/speech")
                .header(header::HOST, "track.local:8080")
                .header(header::CONTENT_TYPE, "application/json");
            if let Some(token) = token {
                request = request.header(header::COOKIE, format!("{SESSION_COOKIE}={token}"));
            }
            let body = body.map_or_else(Body::empty, |body| Body::from(body.to_string()));
            let response = self
                .service
                .clone()
                .oneshot(request.body(body).unwrap())
                .await
                .unwrap();
            let status = response.status();
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            let value = if bytes.is_empty() {
                Value::Null
            } else {
                serde_json::from_slice(&bytes).unwrap()
            };
            (status, value)
        }
    }

    #[tokio::test]
    async fn admins_switch_speech_events_and_voices() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let (status, body) = f.call(Method::GET, admin, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            json!({"output": "auto", "muted": [], "short": [], "voices": {},
                   "engines": {"piper": true, "espeak": true}})
        );

        let changed = json!({
            "output": "browser",
            "muted": ["lap_completed", "fastest_lap"],
            "short": ["finished"],
            "voices": {"de": "de_DE-kerstin-low", "en": "espeak-ng"},
        });
        let (status, body) = f.call(Method::PUT, admin, Some(changed)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["muted"], json!(["fastest_lap", "lap_completed"]));
        assert_eq!(body["short"], json!(["finished"]));
        let (_, body) = f.call(Method::GET, admin, None).await;
        assert_eq!(body["output"], "browser");
        assert_eq!(
            body["voices"],
            json!({"de": "de_DE-kerstin-low", "en": "espeak-ng"})
        );
        // Every browser follows them.
        let speech = &snapshot(&f.app)["speech"];
        assert_eq!(speech["output"], "browser");
        assert_eq!(speech["short"], json!(["finished"]));
        assert_eq!(speech["voices"]["de"], "de_DE-kerstin-low");
    }

    #[tokio::test]
    async fn a_voice_must_speak_its_language() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let base = json!({"output": "auto", "muted": [], "short": []});
        for voices in [
            json!({"de": "en_GB-alan-medium"}),
            json!({"de": "gone"}),
            json!({"fr": "de_DE-thorsten-medium"}),
        ] {
            let mut body = base.clone();
            body["voices"] = voices.clone();
            let (status, reply) = f.call(Method::PUT, admin, Some(body)).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{voices}");
            assert_eq!(reply, json!({"error": "unknown_voice"}));
        }
        for wrong in [
            json!({"enabled": true, "muted": ["Fastest Lap"], "voices": {}}),
            json!({"enabled": true, "muted": [], "voices": {"Deutsch": "espeak-ng"}}),
            json!({"enabled": true, "muted": []}),
            json!({"output": "auto", "muted": [], "short": [], "voices": {}, "extra": 1}),
        ] {
            let (status, _) = f.call(Method::PUT, admin, Some(wrong.clone())).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
        }
        let (_, body) = f.call(Method::GET, admin, None).await;
        assert_eq!(body["voices"], json!({}));
    }

    #[tokio::test]
    async fn only_administrators_see_and_change_them() {
        let f = fixture();
        let body = json!({"output": "off", "muted": [], "short": [], "voices": {}});
        let (status, _) = f.call(Method::GET, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let race_control = Some(f.race_control.as_str());
        let (status, _) = f.call(Method::GET, race_control, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = f.call(Method::PUT, race_control, Some(body)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(snapshot(&f.app)["speech"]["output"], "auto");
    }
}
