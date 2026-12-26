//! The speech settings of every display, for administrators:
//! `GET` and `PUT /api/settings/speech`, in the terms of the versions before
//! the speech table (`FormerSettings`). Who speaks (`output`: `auto`, the
//! service if it can, else the browser; `server`; `browser`; or `off`),
//! which race events none speaks (signal tones stay as each display has
//! them), the voice of each language, a Piper model or eSpeak NG, and how
//! Piper pronounces words it reads wrong (only the service needs these). The
//! service keeps them in the database and sends them to every browser in
//! the snapshot (`speech`); the displays follow them. `GET` also says which
//! engines were found. `GET /api/settings/speech/cache` says how many
//! spoken texts the cache holds and how large they are, `DELETE` clears
//! it. `Api` in `ui/src/lib/api/client.ts` calls it (types in
//! `ui/src/lib/api/speech.ts`).

use std::collections::{BTreeMap, BTreeSet};

use axum::Json;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use serde::{Deserialize, Serialize};
use slotpilot_store::speech_entries::{
    former_output, former_voices, from_former, is_speech_language,
};
use slotpilot_store::{Role, SpeechOutput, SpeechSettings};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::App;
use crate::auth::Auth;
use crate::openapi::NeedsLogin;
use crate::speech::{CacheSize, MAX_TEXT_CHARS, Speech};
use crate::speech_prepare::{MAX_PREPARED, PrepareItem, PrepareStatus, Preparer};

/// The most race events that may be muted or short, and the longest name
/// of one.
const MAX_MUTED: usize = 64;
const MAX_KIND_CHARS: usize = 40;
/// The most words per language that are pronounced otherwise, and the
/// longest word and pronunciation.
const MAX_WORDS: usize = 200;
pub(crate) const MAX_WORD_CHARS: usize = 60;

#[derive(Clone)]
pub struct SpeechSettingsState {
    pub auth: Auth,
    pub app: App,
    pub speech: Speech,
    pub preparer: Preparer,
}

pub fn router(state: SpeechSettingsState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<SpeechSettingsState> {
    OpenApiRouter::new()
        .routes(routes!(settings, set_settings))
        .routes(routes!(cache, clear_cache))
        .routes(routes!(prepare))
}

/// Which engines were found on the service machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = SpeechEngines)]
struct Engines {
    piper: bool,
    espeak: bool,
}

/// The speech settings as they were before the speech table: one choice of
/// who speaks and a voice per language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = SpeechSettingsInput)]
struct FormerSettings {
    /// Who speaks announcements, if anyone; signal tones do not depend on
    /// it.
    output: SpeechOutput,
    /// The kinds of race event no display speaks, e.g. `fastest_lap`.
    muted: BTreeSet<String>,
    /// The kinds of race event spoken in their short form: the drivers'
    /// names but no times, positions or numbers.
    short: BTreeSet<String>,
    /// Whether announcements without times are prepared ahead for the
    /// drivers on the track.
    prepare: bool,
    /// The voice of the service that speaks each language, by language
    /// code (a Piper voice's id or `espeak-ng`); a language left out gets
    /// the default voice.
    voices: BTreeMap<String, String>,
    /// How Piper is told to pronounce words it reads wrong: by language
    /// code, each word or phrase with how to write it so that it sounds
    /// right, e.g. `Chaos` as `Kaos`. Whole words, in any case; the texts
    /// shown stay as they are.
    pronunciations: BTreeMap<String, BTreeMap<String, String>>,
}

impl From<SpeechSettings> for FormerSettings {
    fn from(settings: SpeechSettings) -> Self {
        FormerSettings {
            output: former_output(settings.speak, &settings.entries),
            voices: former_voices(&settings.entries),
            muted: settings.muted,
            short: settings.short,
            prepare: settings.prepare,
            pronunciations: settings.pronunciations,
        }
    }
}

impl FormerSettings {
    /// These settings in place of `current`. The table stays as long as it
    /// says the same in these terms, and off only switches it off; another
    /// choice or voice makes it anew, which loses what these terms cannot
    /// say. The seconds an entry has always stay.
    fn over(self, current: SpeechSettings) -> SpeechSettings {
        let (speak, entries) = (current.speak, current.entries);
        let says = |speak| former_output(speak, &entries) == self.output;
        let (speak, entries) = if former_voices(&entries) != self.voices {
            from_former(self.output, &self.voices)
        } else if says(speak) {
            (speak, entries)
        } else if self.output == SpeechOutput::Off || says(true) {
            (self.output != SpeechOutput::Off, entries)
        } else {
            from_former(self.output, &self.voices)
        };
        SpeechSettings {
            speak,
            entries,
            fallback_after_s: current.fallback_after_s,
            muted: self.muted,
            short: self.short,
            prepare: self.prepare,
            pronunciations: self.pronunciations,
        }
    }
}

/// The speech output of every display, and the engines found.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = SpeechSettings)]
struct SettingsDto {
    #[serde(flatten)]
    settings: FormerSettings,
    engines: Engines,
}

fn dto(settings: SpeechSettings, speech: &Speech) -> SettingsDto {
    let (piper, espeak) = speech.engines();
    SettingsDto {
        settings: settings.into(),
        engines: Engines { piper, espeak },
    }
}

/// Whether `kind` looks like the kind of a race event: lower case and `_`.
fn is_kind(kind: &str) -> bool {
    !kind.is_empty()
        && kind.len() <= MAX_KIND_CHARS
        && kind.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

/// Whether `words` is a list of words and how to pronounce them: not too
/// many or long, none empty or with outer spaces or control characters, and
/// no word twice in another case.
fn are_words(words: &BTreeMap<String, String>) -> bool {
    let is_text = |text: &String| {
        !text.is_empty()
            && text.trim() == text
            && text.chars().count() <= MAX_WORD_CHARS
            && !text.chars().any(char::is_control)
    };
    let distinct: BTreeSet<String> = words.keys().map(|word| word.to_lowercase()).collect();
    words.len() <= MAX_WORDS
        && distinct.len() == words.len()
        && words
            .iter()
            .all(|(word, spoken)| is_text(word) && is_text(spoken))
}

/// Checks `body`: event kinds, languages and pronunciations well formed, and every voice
/// one that speaks its language now.
fn checked(body: FormerSettings, speech: &Speech) -> Result<FormerSettings, ApiError> {
    if body.muted.len() > MAX_MUTED
        || body.short.len() > MAX_MUTED
        || !body
            .muted
            .iter()
            .chain(&body.short)
            .all(|kind| is_kind(kind))
        || !body
            .voices
            .keys()
            .chain(body.pronunciations.keys())
            .all(|language| is_speech_language(language))
        || !body.pronunciations.values().all(are_words)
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
    Ok(body)
}

/// Runs `work` where it may block, for `role` and above only.
async fn as_role<T: Send + 'static>(
    state: &SpeechSettingsState,
    headers: &HeaderMap,
    role: Role,
    work: impl FnOnce(&SpeechSettingsState) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let state = state.clone();
    let token = credential(headers);
    let result = tokio::task::spawn_blocking(move || {
        state.auth.require_role(token.as_deref(), role)?;
        work(&state)
    })
    .await;
    result.unwrap_or_else(|error| {
        tracing::error!("{error}");
        Err(ApiError::Code(ErrorCode::Internal))
    })
}

/// Read the speech output settings
///
/// Who speaks, which race events none speaks or speaks short, the voice of
/// each language, how Piper pronounces words, and which engines were found.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/settings/speech",
    tag = "settings",
    operation_id = "getSpeechSettings",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The settings", body = SettingsDto), NeedsLogin)
)]
async fn settings(
    State(state): State<SpeechSettingsState>,
    headers: HeaderMap,
) -> ApiResult<Json<SettingsDto>> {
    as_role(&state, &headers, Role::Admin, |state| {
        Ok(Json(dto(state.app.speech_settings(), &state.speech)))
    })
    .await
}

/// Change the speech output settings
///
/// Every display follows them at once. At most 64 event kinds each in
/// `muted` and `short`, and at most 200 words per language in
/// `pronunciations`, each at most 60 characters long.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/settings/speech",
    tag = "settings",
    operation_id = "setSpeechSettings",
    extensions(("x-stability" = json!("experimental"))),
    request_body = FormerSettings,
    responses(
        (status = OK, description = "The settings as saved", body = SettingsDto),
        (status = BAD_REQUEST, description = "Not the expected JSON, too many or malformed \
                                              event kinds or pronunciations, or no \
                                              language code \
                                              (`bad_request`)"),
        (status = NOT_FOUND, description = "A voice that does not speak its language \
                                            (`unknown_voice`)"),
        NeedsLogin,
    )
)]
async fn set_settings(
    State(state): State<SpeechSettingsState>,
    headers: HeaderMap,
    body: Result<Json<FormerSettings>, JsonRejection>,
) -> ApiResult<Json<SettingsDto>> {
    let Json(body) = body?;
    as_role(&state, &headers, Role::Admin, move |state| {
        let settings = checked(body, &state.speech)?.over(state.app.speech_settings());
        state
            .app
            .set_speech_settings(settings.clone())
            .map_err(|error| {
                tracing::error!("cannot write the speech settings: {error}");
                ApiError::Code(ErrorCode::Internal)
            })?;
        // Other entries or pronunciations need other files.
        state.preparer.wake();
        Ok(Json(dto(settings, &state.speech)))
    })
    .await
}

/// How much the cache holds (apart from speech said once), and how far
/// the preparation got.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = SpeechCache)]
struct CacheDto {
    #[serde(flatten)]
    size: CacheSize,
    prepared: PrepareStatus,
}

/// The speech cache
///
/// How many spoken texts it holds and how large they are, and how far the
/// preparation of announcements got.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/settings/speech/cache",
    tag = "settings",
    operation_id = "getSpeechCache",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The cache", body = CacheDto), NeedsLogin)
)]
async fn cache(
    State(state): State<SpeechSettingsState>,
    headers: HeaderMap,
) -> ApiResult<Json<CacheDto>> {
    as_role(&state, &headers, Role::Admin, |state| {
        Ok(Json(CacheDto {
            size: state.speech.cache_size(),
            prepared: state.preparer.status(),
        }))
    })
    .await
}

/// Clear the speech cache
///
/// Prepared announcements come back as the preparation runs again.
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/settings/speech/cache",
    tag = "settings",
    operation_id = "clearSpeechCache",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = NO_CONTENT, description = "Cleared"), NeedsLogin)
)]
async fn clear_cache(
    State(state): State<SpeechSettingsState>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    as_role(&state, &headers, Role::Admin, |state| {
        state.speech.forget_cache();
        state.preparer.wake();
        tracing::info!("speech cache cleared");
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// The announcements to prepare ahead, as race control sends them.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = SpeechToPrepare)]
#[serde(deny_unknown_fields)]
struct PrepareBody {
    items: Vec<PrepareItem>,
}

/// Announcements to prepare ahead
///
/// The texts without times that the displays may ask for, in every UI
/// language; the service speaks them into its cache while nothing else
/// waits and forgets those no longer listed. At most 2000 items, each text
/// at most 200 characters.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/speech/prepare",
    tag = "speech",
    operation_id = "setSpeechToPrepare",
    extensions(("x-stability" = json!("experimental"))),
    request_body = PrepareBody,
    responses(
        (status = NO_CONTENT, description = "Kept"),
        (status = BAD_REQUEST, description = "Not the expected JSON, too many items, no \
                                              language code or a text too long \
                                              (`bad_request`)"),
        NeedsLogin,
    )
)]
async fn prepare(
    State(state): State<SpeechSettingsState>,
    headers: HeaderMap,
    body: Result<Json<PrepareBody>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let Json(body) = body?;
    let fits = body.items.len() <= MAX_PREPARED
        && body.items.iter().all(|item| {
            is_speech_language(&item.language)
                && item.text.chars().count() <= MAX_TEXT_CHARS
                && item.voice.as_ref().is_none_or(|voice| voice.len() <= 200)
        });
    if !fits {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    }
    as_role(&state, &headers, Role::RaceControl, move |state| {
        state.preparer.set_items(body.items).map_err(|error| {
            tracing::error!("cannot keep the announcements to prepare: {error}");
            ApiError::Code(ErrorCode::Internal)
        })?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[cfg(test)]
mod tests {
    use axum::Router;

    use axum::http::Method;
    use serde_json::{Value, json};
    use slotpilot_store::{Database, SpeechEntry, SpeechEntryKind};
    use tempfile::TempDir;

    use super::*;
    use crate::test_support;

    /// The routes as the service serves them.
    fn router(state: SpeechSettingsState) -> Router {
        super::router(state).split_for_parts().0
    }

    use crate::app::tests::{app, status as live_status};
    use crate::speech::tests::{add_voice, speech};
    use crate::speech_table::SpeechTable;

    struct Fixture {
        service: Router,
        speech: Speech,
        preparer: Preparer,
        app: App,
        admin: String,
        race_control: String,
        _folders: (TempDir, TempDir),
    }

    /// With Piper (a German and an English voice) and eSpeak NG.
    fn fixture() -> Fixture {
        let (app, _events, app_folder) = app();
        let (speech, _jobs, speech_folder) = speech(true, true);
        let settings = app.clone();
        let table = SpeechTable::new(speech.clone(), move || settings.speech_settings());
        let preparer = Preparer::new(table, speech_folder.path());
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
                speech: speech.clone(),
                preparer: preparer.clone(),
            }),
            preparer,
            speech,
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
            self.call_at("/api/settings/speech", method, token, body)
                .await
        }

        async fn call_at(
            &self,
            uri: &str,
            method: Method,
            token: Option<&str>,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            test_support::call(&self.service, method, uri, token, body).await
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
            json!({"output": "auto", "muted": [], "short": [], "prepare": true, "voices": {}, "pronunciations": SpeechSettings::default().pronunciations,
                   "engines": {"piper": true, "espeak": true}})
        );

        let changed = json!({
            "output": "browser",
            "muted": ["lap_completed", "fastest_lap"],
            "short": ["finished"],
            "prepare": false,
            "voices": {"de": "de_DE-kerstin-low", "en": "espeak-ng"}, "pronunciations": {},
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
        let speech = &live_status(&f.app)["speech"];
        assert_eq!(speech["output"], "browser");
        assert_eq!(speech["short"], json!(["finished"]));
        let entries = speech["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 1, "the browser alone: {entries:?}");
        assert_eq!(entries[0]["kind"], "browser");
    }

    #[test]
    fn the_former_terms_leave_the_table_as_far_as_they_can() {
        let entry = |id: &str, language: Option<&str>, kind| SpeechEntry {
            id: id.to_owned(),
            on: true,
            language: language.map(str::to_owned),
            kind,
        };
        // Nothing the former terms could say: the browser between.
        let current = SpeechSettings {
            entries: vec![
                entry("mine", Some("de"), SpeechEntryKind::EspeakNg),
                entry("tv", Some("en"), SpeechEntryKind::Browser),
                entry("rest", None, SpeechEntryKind::EspeakNg),
            ],
            fallback_after_s: 8,
            ..SpeechSettings::default()
        };
        let former = FormerSettings::from(current.clone());
        assert_eq!(former.output, SpeechOutput::Auto);
        assert_eq!(former.voices, [("de".into(), "espeak-ng".into())].into());
        assert_eq!(former.clone().over(current.clone()), current);

        // Another setting leaves the table alone.
        let mut changed = former.clone();
        changed.prepare = false;
        let saved = changed.over(current.clone());
        assert_eq!(saved.entries, current.entries);
        assert!(!saved.prepare);

        // Off and on again.
        let mut off = former.clone();
        off.output = SpeechOutput::Off;
        let saved = off.over(current.clone());
        assert_eq!((saved.speak, &saved.entries), (false, &current.entries));
        assert_eq!(former.clone().over(saved), current);

        // Another choice or voice makes it anew.
        let mut server = former.clone();
        server.output = SpeechOutput::Server;
        let mut voice = former.clone();
        voice.voices.insert("en".into(), "espeak-ng".into());
        for changed in [server, voice] {
            let saved = changed.clone().over(current.clone());
            assert_eq!(FormerSettings::from(saved.clone()), changed);
            assert_ne!(saved.entries, current.entries);
            assert_eq!(saved.fallback_after_s, 8);
        }
    }

    #[tokio::test]
    async fn a_voice_must_speak_its_language() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let base = json!({"output": "auto", "muted": [], "short": [], "prepare": true,
                          "pronunciations": {}});
        for voices in [
            json!({"de": "en_GB-alan-medium"}),
            json!({"de": "gone"}),
            json!({"fr": "de_DE-thorsten-medium"}),
        ] {
            let mut body = base.clone();
            body["voices"] = voices.clone();
            let (status, reply) = f.call(Method::PUT, admin, Some(body)).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{voices}");
            assert_eq!(reply, test_support::problem_named("unknown_voice"));
        }
        for wrong in [
            json!({"output": "auto", "muted": ["Fastest Lap"], "short": [], "prepare": true, "voices": {}, "pronunciations": {}}),
            json!({"output": "auto", "muted": [], "short": ["Finished!"], "prepare": true, "voices": {}, "pronunciations": {}}),
            json!({"output": "auto", "muted": [], "short": [], "prepare": true, "voices": {"Deutsch": "espeak-ng"}, "pronunciations": {}}),
            json!({"output": "auto", "muted": [], "short": [], "voices": {}, "pronunciations": {}}),
            json!({"output": "auto", "muted": [], "short": [], "prepare": true, "pronunciations": {}}),
            json!({"output": "auto", "muted": [], "short": [], "prepare": true, "voices": {}}),
            json!({"output": "loud", "muted": [], "short": [], "prepare": true, "voices": {}, "pronunciations": {}}),
            json!({"enabled": true, "muted": [], "short": [], "prepare": true, "voices": {}, "pronunciations": {}}),
        ] {
            let (status, _) = f.call(Method::PUT, admin, Some(wrong.clone())).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
        }
        let (_, body) = f.call(Method::GET, admin, None).await;
        assert_eq!(body["voices"], json!({}));
    }

    #[tokio::test]
    async fn admins_set_how_words_are_pronounced() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let body = |pronunciations: Value| {
            json!({"output": "auto", "muted": [], "short": [], "prepare": true, "voices": {},
                   "pronunciations": pronunciations})
        };
        let list = json!({"de": {"Chaos": "Kaos"}});
        let (status, reply) = f.call(Method::PUT, admin, Some(body(list.clone()))).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(reply["pronunciations"], list);
        assert_eq!(
            f.app.speech_settings().pronunciations["de"]["Chaos"],
            "Kaos"
        );

        let long = "x".repeat(MAX_WORD_CHARS + 1);
        let many: serde_json::Map<_, _> = (0..=MAX_WORDS)
            .map(|i| (format!("w{i}"), json!("x")))
            .collect();
        for wrong in [
            json!({"Deutsch": {"Chaos": "Kaos"}}),
            json!({"de": {"": "Kaos"}}),
            json!({"de": {" Chaos": "Kaos"}}),
            json!({"de": {"Chaos": " "}}),
            json!({"de": {"Chaos": "Ka\nos"}}),
            json!({"de": {"Chaos": long}}),
            json!({"de": {"Chaos": "Kaos", "chaos": "Kaoss"}}),
            json!({"de": many}),
        ] {
            let (status, _) = f.call(Method::PUT, admin, Some(body(wrong.clone()))).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
        }
        let (_, reply) = f.call(Method::GET, admin, None).await;
        assert_eq!(reply["pronunciations"], list);
    }

    #[tokio::test]
    async fn only_administrators_see_and_change_them() {
        let f = fixture();
        let body = json!({"output": "off", "muted": [], "short": [], "prepare": true, "voices": {}, "pronunciations": {}});
        let (status, _) = f.call(Method::GET, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let race_control = Some(f.race_control.as_str());
        let (status, _) = f.call(Method::GET, race_control, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = f.call(Method::PUT, race_control, Some(body)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(live_status(&f.app)["speech"]["output"], "auto");
    }

    #[tokio::test]
    async fn admins_see_and_clear_the_cache() {
        let f = fixture();
        f.speech.synthesize("de", None, "Start!").unwrap();
        let uri = "/api/settings/speech/cache";
        let race_control = Some(f.race_control.as_str());
        let (status, _) = f.call_at(uri, Method::GET, race_control, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = f.call_at(uri, Method::DELETE, race_control, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let admin = Some(f.admin.as_str());
        let (status, body) = f.call_at(uri, Method::GET, admin, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["files"], 1);
        assert!(body["bytes"].as_u64().unwrap() > 0);
        let (status, _) = f.call_at(uri, Method::DELETE, admin, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, body) = f.call_at(uri, Method::GET, admin, None).await;
        assert_eq!(body["files"], 0);
        assert_eq!(body["bytes"], 0);
        assert_eq!(
            body["prepared"],
            json!({"enabled": true, "total": 0, "done": 0})
        );
    }

    #[tokio::test]
    async fn race_control_sends_what_to_prepare() {
        let f = fixture();
        let items = json!({"items": [
            {"language": "de", "voice": null, "text": "Max im Ziel"},
            {"language": "en", "text": "Max finished"},
        ]});
        let uri = "/api/speech/prepare";
        let (status, _) = f.call_at(uri, Method::PUT, None, Some(items.clone())).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let race_control = Some(f.race_control.as_str());
        let (status, _) = f.call_at(uri, Method::PUT, race_control, Some(items)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        f.preparer.pass();
        assert_eq!(f.preparer.status().done, 2);

        let long = "x".repeat(MAX_TEXT_CHARS + 1);
        for wrong in [
            json!({"items": [{"language": "Deutsch", "text": "x"}]}),
            json!({"items": [{"language": "de", "text": long}]}),
            json!({"items": [{"language": "de", "text": "x", "extra": 1}]}),
        ] {
            let (status, _) = f
                .call_at(uri, Method::PUT, race_control, Some(wrong.clone()))
                .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
        }

        // Switched off, the settings say so and nothing more is prepared.
        let admin = Some(f.admin.as_str());
        let off = json!({"output": "auto", "muted": [], "short": [], "prepare": false, "voices": {}, "pronunciations": {}});
        f.call(Method::PUT, admin, Some(off)).await;
        assert!(!f.preparer.status().enabled);
        let (_, body) = f
            .call_at("/api/settings/speech/cache", Method::GET, admin, None)
            .await;
        assert_eq!(body["prepared"]["enabled"], false);
        assert_eq!(live_status(&f.app)["speech"]["prepare"], false);
    }

    #[tokio::test]
    async fn answers_match_the_specification() {
        use crate::openapi::assert_matches;
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let (_, settings) = f.call(Method::GET, admin, None).await;
        assert_matches(
            json!({"$ref": "#/components/schemas/SpeechSettings"}),
            &settings,
        );
        let mut input = settings.clone();
        input.as_object_mut().unwrap().remove("engines");
        assert_matches(
            json!({"$ref": "#/components/schemas/SpeechSettingsInput"}),
            &input,
        );
        let (status, saved) = f.call(Method::PUT, admin, Some(input)).await;
        assert_eq!(status, StatusCode::OK);
        assert_matches(
            json!({"$ref": "#/components/schemas/SpeechSettings"}),
            &saved,
        );
        let (_, cache) = f
            .call_at("/api/settings/speech/cache", Method::GET, admin, None)
            .await;
        assert_matches(json!({"$ref": "#/components/schemas/SpeechCache"}), &cache);
        let items = json!({"items": [{"language": "de", "text": "Start"}]});
        assert_matches(
            json!({"$ref": "#/components/schemas/SpeechToPrepare"}),
            &items,
        );
    }
}
