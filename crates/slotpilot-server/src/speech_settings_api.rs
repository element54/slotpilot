//! The speech settings of every display, for administrators:
//! `GET` and `PUT /api/settings/speech`: whether announcements are spoken,
//! the table of who speaks them (`entries`, `speech_entries.rs` in the
//! store) with the seconds an entry has, which race events none speaks
//! (signal tones stay as each display has them), and how Piper pronounces
//! words it reads wrong (only the service needs these). The service keeps
//! them in the database and sends what the displays need of them to every
//! browser in the snapshot (`speech`). `GET` also says which engines were
//! found and which entries are paused after errors.
//! `GET /api/settings/speech/cache` says how many spoken texts the cache
//! holds and how large they are, `DELETE` clears it. `Api` in
//! `ui/src/lib/api/client.ts` calls it (types in `ui/src/lib/api/speech.ts`).

use std::collections::{BTreeMap, BTreeSet};

use axum::Json;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use serde::{Deserialize, Serialize};
use slotpilot_store::speech_entries::{check_entries, is_speech_language};
use slotpilot_store::{Role, SpeechEntry, SpeechEntryKind, SpeechSettings};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::App;
use crate::auth::Auth;
use crate::openapi::NeedsLogin;
use crate::speech::{CacheSize, MAX_TEXT_CHARS, Speech};
use crate::speech_engine::Engine;
use crate::speech_health::Paused;
use crate::speech_prepare::{MAX_PREPARED, PrepareItem, PrepareStatus, Preparer};
use crate::speech_table::SpeechTable;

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
    pub table: SpeechTable,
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

/// The speech settings as administrators change them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = SpeechSettingsInput)]
struct SettingsBody {
    /// Whether announcements are spoken at all; signal tones do not depend
    /// on it.
    speak: bool,
    /// Who speaks them, in the order of preference: a display takes the
    /// first entry that is on and can speak its language, and the next one
    /// if that fails or takes too long.
    #[schema(max_items = 32)]
    entries: Vec<SpeechEntry>,
    /// After how many seconds the next entry speaks instead.
    #[schema(minimum = 1, maximum = 15)]
    fallback_after_s: u32,
    /// The kinds of race event no display speaks, e.g. `fastest_lap`.
    muted: BTreeSet<String>,
    /// The kinds of race event spoken in their short form: the drivers'
    /// names but no times, positions or numbers.
    short: BTreeSet<String>,
    /// Whether announcements without times are prepared ahead for the
    /// drivers on the track.
    prepare: bool,
    /// How Piper is told to pronounce words it reads wrong: by language
    /// code, each word or phrase with how to write it so that it sounds
    /// right, e.g. `Chaos` as `Kaos`. Whole words, in any case; the texts
    /// shown stay as they are.
    pronunciations: BTreeMap<String, BTreeMap<String, String>>,
}

impl From<SpeechSettings> for SettingsBody {
    fn from(settings: SpeechSettings) -> Self {
        SettingsBody {
            speak: settings.speak,
            entries: settings.entries,
            fallback_after_s: settings.fallback_after_s,
            muted: settings.muted,
            short: settings.short,
            prepare: settings.prepare,
            pronunciations: settings.pronunciations,
        }
    }
}

impl From<SettingsBody> for SpeechSettings {
    fn from(body: SettingsBody) -> Self {
        SpeechSettings {
            speak: body.speak,
            entries: body.entries,
            fallback_after_s: body.fallback_after_s,
            muted: body.muted,
            short: body.short,
            prepare: body.prepare,
            pronunciations: body.pronunciations,
        }
    }
}

/// The speech output of every display, the engines found and the entries
/// paused.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = SpeechSettings)]
struct SettingsDto {
    #[serde(flatten)]
    settings: SettingsBody,
    engines: Engines,
    /// The entries skipped after errors now, by language.
    paused: Vec<Paused>,
}

fn dto(settings: SpeechSettings, table: &SpeechTable) -> SettingsDto {
    let (piper, espeak) = table.speech().engines();
    SettingsDto {
        settings: settings.into(),
        engines: Engines { piper, espeak },
        paused: table.paused(),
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

/// Whether each voice chosen in `entries` speaks its language now, or was
/// chosen for it in the `current` table already: a voice may be missing for
/// a while, which must not keep the other settings from being changed.
fn voices_known(entries: &[SpeechEntry], current: &[SpeechEntry], speech: &Speech) -> bool {
    let voices = speech.voices();
    entries.iter().all(|entry| {
        let (SpeechEntryKind::Piper { voice: Some(id) }, Some(language)) =
            (&entry.kind, &entry.language)
        else {
            return true;
        };
        voices
            .iter()
            .any(|voice| voice.engine == Engine::Piper && &voice.id == id && voice.speaks(language))
            || current
                .iter()
                .any(|other| other.kind == entry.kind && other.language == entry.language)
    })
}

/// The settings `body` asks for in place of `current`, if they are well
/// formed: the table, event kinds, languages and pronunciations.
fn checked(
    body: SettingsBody,
    current: &SpeechSettings,
    speech: &Speech,
) -> Result<SpeechSettings, ApiError> {
    let kinds_fit = |kinds: &BTreeSet<String>| {
        kinds.len() <= MAX_MUTED && kinds.iter().all(|kind| is_kind(kind))
    };
    let words_fit = |words: &BTreeMap<_, BTreeMap<_, _>>| {
        words
            .keys()
            .all(|language: &String| is_speech_language(language))
            && words.values().all(are_words)
    };
    if !kinds_fit(&body.muted)
        || !kinds_fit(&body.short)
        || !words_fit(&body.pronunciations)
        || check_entries(&body.entries, body.fallback_after_s).is_err()
    {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    }
    if !voices_known(&body.entries, &current.entries, speech) {
        return Err(ApiError::Code(ErrorCode::UnknownVoice));
    }
    Ok(body.into())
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
/// Whether announcements are spoken and by whom, which race events none
/// speaks or speaks short, how Piper pronounces words, which engines were
/// found and which entries are paused after errors.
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
        Ok(Json(dto(state.app.speech_settings(), &state.table)))
    })
    .await
}

/// Change the speech output settings
///
/// Every display follows them at once. At most 32 `entries`, none twice
/// with the same kind, language and voice, each `id` unique, of 1 to 40
/// lower-case letters, digits and `-`; a `voice` needs a `language`. A voice
/// not installed is taken only where the table had it for that language
/// already. At most 64 event kinds each in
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
    request_body = SettingsBody,
    responses(
        (status = OK, description = "The settings as saved", body = SettingsDto),
        (status = BAD_REQUEST, description = "Not the expected JSON, or entries, seconds, \
                                              event kinds, pronunciations or language \
                                              codes that are malformed, twice or too \
                                              many (`bad_request`)"),
        (status = NOT_FOUND, description = "A voice that does not speak its language \
                                            (`unknown_voice`)"),
        NeedsLogin,
    )
)]
async fn set_settings(
    State(state): State<SpeechSettingsState>,
    headers: HeaderMap,
    body: Result<Json<SettingsBody>, JsonRejection>,
) -> ApiResult<Json<SettingsDto>> {
    let Json(body) = body?;
    as_role(&state, &headers, Role::Admin, move |state| {
        let settings = checked(body, &state.app.speech_settings(), state.table.speech())?;
        state
            .app
            .set_speech_settings(settings.clone())
            .map_err(|error| {
                tracing::error!("cannot write the speech settings: {error}");
                ApiError::Code(ErrorCode::Internal)
            })?;
        // Other entries or pronunciations need other files.
        state.preparer.wake();
        Ok(Json(dto(settings, &state.table)))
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
            size: state.table.speech().cache_size(),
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
        state.table.speech().forget_cache();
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
    use slotpilot_store::Database;
    use tempfile::TempDir;

    use super::*;
    use crate::test_support;

    /// The routes as the service serves them.
    fn router(state: SpeechSettingsState) -> Router {
        super::router(state).split_for_parts().0
    }

    use crate::app::tests::{app, status as live_status};
    use crate::speech::tests::{add_voice, speech, step_speech, until};
    use crate::speech_table::tests::request;

    struct Fixture {
        service: Router,
        table: SpeechTable,
        preparer: Preparer,
        app: App,
        admin: String,
        race_control: String,
        _folders: (TempDir, TempDir),
    }

    /// With Piper (a German and an English voice) and eSpeak NG.
    fn fixture() -> Fixture {
        let (speech, _jobs, folder) = speech(true, true);
        fixture_with(speech, folder)
    }

    /// `speech` with its data in `speech_folder`, which gets the voices.
    fn fixture_with(speech: Speech, speech_folder: TempDir) -> Fixture {
        let (app, _events, app_folder) = app();
        let settings = app.clone();
        let table = SpeechTable::new(speech, move || settings.speech_settings());
        let preparer = Preparer::new(table.clone(), speech_folder.path());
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
                table: table.clone(),
                preparer: preparer.clone(),
            }),
            preparer,
            table,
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

    /// Settings to save: the table `entries` and otherwise the defaults,
    /// without pronunciations.
    fn with_entries(entries: Value) -> Value {
        json!({"speak": true, "entries": entries, "fallback_after_s": 5, "muted": [],
               "short": [], "prepare": true, "pronunciations": {}})
    }

    fn piper(id: &str, language: Option<&str>, voice: Option<&str>) -> Value {
        json!({"id": id, "on": true, "language": language, "kind": "piper", "voice": voice})
    }

    fn other(id: &str, kind: &str) -> Value {
        json!({"id": id, "on": true, "language": null, "kind": kind})
    }

    #[tokio::test]
    async fn admins_change_who_speaks_and_what() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let (status, body) = f.call(Method::GET, admin, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            json!({"speak": true,
                   "entries": [piper("piper", None, None), other("espeak-ng", "espeak-ng"),
                               other("browser", "browser")],
                   "fallback_after_s": 5, "muted": [], "short": [], "prepare": true,
                   "pronunciations": SpeechSettings::default().pronunciations,
                   "engines": {"piper": true, "espeak": true}, "paused": []})
        );

        let mut off = other("espeak-ng", "espeak-ng");
        off["on"] = json!(false);
        let entries = json!([
            other("browser", "browser"),
            piper("piper-2", Some("de"), Some("de_DE-kerstin-low")),
            off,
        ]);
        let mut changed = with_entries(entries.clone());
        changed["fallback_after_s"] = json!(8);
        changed["muted"] = json!(["lap_completed", "fastest_lap"]);
        changed["short"] = json!(["finished"]);
        changed["prepare"] = json!(false);
        let (status, saved) = f.call(Method::PUT, admin, Some(changed)).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(saved["entries"], entries);
        assert_eq!(saved["fallback_after_s"], 8);
        assert_eq!(saved["muted"], json!(["fastest_lap", "lap_completed"]));
        assert_eq!(saved["short"], json!(["finished"]));
        let (_, body) = f.call(Method::GET, admin, None).await;
        assert_eq!(body, saved);
        // Every browser follows them, by the entries that are on.
        let speech = &live_status(&f.app)["speech"];
        assert_eq!(speech["fallback_after_s"], 8);
        assert_eq!(speech["short"], json!(["finished"]));
        let ids = speech["entries"].as_array().unwrap().iter();
        let ids: Vec<_> = ids.map(|entry| entry["id"].clone()).collect();
        assert_eq!(ids, ["browser", "piper-2"]);

        // Nobody speaks, and the table stays.
        let mut silent = with_entries(entries.clone());
        silent["speak"] = json!(false);
        let (_, saved) = f.call(Method::PUT, admin, Some(silent)).await;
        assert_eq!(saved["speak"], false);
        assert_eq!(saved["entries"], entries);
        assert_eq!(live_status(&f.app)["speech"]["speak"], false);
        let (status, _) = f
            .call(Method::PUT, admin, Some(with_entries(json!([]))))
            .await;
        assert_eq!(status, StatusCode::OK, "an empty table is fine");
    }

    #[tokio::test]
    async fn malformed_settings_change_nothing() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let (_, before) = f.call(Method::GET, admin, None).await;
        let with = |field: &str, value: Value| {
            let mut body = with_entries(json!([other("browser", "browser")]));
            body[field] = value;
            body
        };
        let without = |field: &str| {
            let mut body = with_entries(json!([]));
            body.as_object_mut().unwrap().remove(field);
            body
        };
        let many: Vec<_> = (0..33)
            .map(|n| {
                let language =
                    format!("{}{}", char::from(b'a' + n / 26), char::from(b'a' + n % 26));
                piper(&format!("piper-{n}"), Some(&language), None)
            })
            .collect();
        for wrong in [
            // As versions up to 0.3.0 took them.
            json!({"output": "off", "muted": [], "short": [], "prepare": true, "voices": {},
                   "pronunciations": {}}),
            without("speak"),
            without("entries"),
            without("fallback_after_s"),
            without("prepare"),
            without("pronunciations"),
            with("muted", json!(["Fastest Lap"])),
            with("short", json!(["Finished!"])),
            with("fallback_after_s", json!(0)),
            with("fallback_after_s", json!(16)),
            with("fallback_after_s", json!(2.5)),
            with("entries", json!([other("a", "parrot")])),
            with("entries", json!([other("A", "browser")])),
            with(
                "entries",
                json!([other("a", "browser"), other("a", "espeak-ng")]),
            ),
            with(
                "entries",
                json!([other("a", "browser"), other("b", "browser")]),
            ),
            with("entries", json!([piper("a", Some("Deutsch"), None)])),
            with(
                "entries",
                json!([piper("a", None, Some("de_DE-kerstin-low"))]),
            ),
            with("entries", json!(many)),
        ] {
            let (status, reply) = f.call(Method::PUT, admin, Some(wrong.clone())).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
            assert_eq!(test_support::code_of(&reply), "bad_request", "{wrong}");
        }
        let (_, after) = f.call(Method::GET, admin, None).await;
        assert_eq!(after, before);
    }

    #[tokio::test]
    async fn a_voice_must_speak_its_language_unless_the_table_had_it() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        for (language, voice) in [
            ("de", "en_GB-alan-medium"),
            ("de", "gone"),
            ("fr", "de_DE-thorsten-medium"),
            ("de", "espeak-ng"),
        ] {
            let body = with_entries(json!([piper("a", Some(language), Some(voice))]));
            let (status, reply) = f.call(Method::PUT, admin, Some(body)).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{language} {voice}");
            assert_eq!(reply, test_support::problem_named("unknown_voice"));
        }

        // A voice that was removed since keeps its place.
        let gone = piper("a", Some("de"), Some("gone"));
        f.app
            .set_speech_settings(SpeechSettings {
                entries: vec![serde_json::from_value(gone.clone()).unwrap()],
                ..SpeechSettings::default()
            })
            .unwrap();
        let mut off = gone;
        off["on"] = json!(false);
        let entries = json!([other("browser", "browser"), off]);
        let (status, saved) = f
            .call(Method::PUT, admin, Some(with_entries(entries.clone())))
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(saved["entries"], entries);
        for (language, voice) in [("en", "gone"), ("de", "gone-too")] {
            let body = with_entries(json!([piper("a", Some(language), Some(voice))]));
            let (status, _) = f.call(Method::PUT, admin, Some(body)).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{language} {voice}");
        }
    }

    #[tokio::test]
    async fn admins_see_the_entries_paused_after_errors() {
        let (speech, steps, folder) = step_speech(true, true);
        let f = fixture_with(speech, folder);
        let admin = Some(f.admin.as_str());
        for text in ["one", "two", "three"] {
            let table = f.table.clone();
            let asked = std::thread::spawn(move || table.speak(&request("piper", "de", text)));
            steps.next().fail();
            assert!(asked.join().unwrap().is_err());
        }
        // The probe that follows.
        steps.next().fail();
        until(|| !f.table.paused().is_empty());
        let (_, body) = f.call(Method::GET, admin, None).await;
        let paused = body["paused"].as_array().unwrap();
        assert_eq!(paused.len(), 1, "{paused:?}");
        assert_eq!(paused[0]["entry"], "piper");
        assert_eq!(paused[0]["language"], "de");
        let seconds = paused[0]["seconds"].as_u64().unwrap();
        assert!((1..=60).contains(&seconds), "{seconds}");
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/SpeechSettings"}),
            &body,
        );
        // Another table gives every entry a new chance.
        let changed = with_entries(json!([piper("piper", None, None)]));
        let (_, saved) = f.call(Method::PUT, admin, Some(changed)).await;
        assert_eq!(saved["paused"], json!([]));
    }

    #[tokio::test]
    async fn admins_set_how_words_are_pronounced() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let body = |pronunciations: Value| {
            let mut body = with_entries(json!([]));
            body["pronunciations"] = pronunciations;
            body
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
        let body = with_entries(json!([]));
        let (status, _) = f.call(Method::GET, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let race_control = Some(f.race_control.as_str());
        let (status, _) = f.call(Method::GET, race_control, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = f.call(Method::PUT, race_control, Some(body)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(f.app.speech_settings(), SpeechSettings::default());
    }

    #[tokio::test]
    async fn admins_see_and_clear_the_cache() {
        let f = fixture();
        f.table.speech().synthesize("de", None, "Start!").unwrap();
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
        let mut off = with_entries(json!([]));
        off["prepare"] = json!(false);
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
        input.as_object_mut().unwrap().remove("paused");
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
