//! Opening a browser on the service machine once the service has started,
//! as the administrators chose on the browser settings page: the start
//! page, any number of saved presets of race views, or nothing. The choice
//! is kept in the database ([`BrowserStart`]); `--no-browser` on the
//! command line skips it. The browser is the system's default, opened by its own program
//! (`xdg-open`, `open`, or the URL handler on Windows); where there is
//! none, e.g. a machine without a display, the service only logs it.
//!
//! `GET` and `PUT /api/settings/browser` read and change the choice, for
//! administrators only; `Api` in `ui/src/lib/api/client.ts` calls them (types
//! in `ui/src/lib/api/settings.ts`).

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::HeaderMap;
use axum::middleware;
use serde::{Deserialize, Serialize};
use slotpilot_control::open;
use slotpilot_control::place::base_url;
use slotpilot_core::LockExt;
use slotpilot_store::{BrowserStart, BrowserTarget, Database, Role};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::auth::Auth;
use crate::openapi::NeedsLogin;

/// The page to open for `target`.
pub fn target_url(addr: SocketAddr, target: &BrowserTarget) -> String {
    let base = base_url(addr);
    match target {
        BrowserTarget::Home => format!("{base}/"),
        BrowserTarget::Preset(slug) => format!("{base}/preset/{slug}"),
    }
}

/// How long to wait before opening the next page, so the browser the
/// first one started is up and takes the others as tabs.
const PAUSE_BETWEEN_PAGES: Duration = Duration::from_secs(2);

/// Opens `url` in the default browser, in the background; a failure is
/// only logged, since the service runs fine without it.
fn open(url: String) {
    std::thread::spawn(move || match open::url(&url) {
        Ok(()) => tracing::info!("opened {url} in the browser"),
        Err(error) => tracing::warn!("cannot open {url} in the browser: {error}"),
    });
}

/// The pages to open for `start`: every target once, a preset only while
/// it exists (`preset_exists`); one deleted since is left out and logged.
pub fn start_urls(
    addr: SocketAddr,
    start: &BrowserStart,
    mut preset_exists: impl FnMut(&str) -> bool,
) -> Vec<String> {
    start
        .targets()
        .iter()
        .filter(|target| match target {
            BrowserTarget::Home => true,
            BrowserTarget::Preset(slug) => {
                let exists = preset_exists(slug);
                if !exists {
                    tracing::warn!("the preset {slug} to open is gone; skipping it");
                }
                exists
            }
        })
        .map(|target| target_url(addr, target))
        .collect()
}

/// Opens what the browser settings ask for, once the service listens on
/// `addr`: each page in turn, a moment apart, in the background.
pub fn open_at_start(addr: SocketAddr, db: &Arc<Mutex<Database>>) {
    let db = db.lock_or_recover();
    let start = match db.browser_start() {
        Ok(start) => start,
        Err(error) => {
            tracing::warn!("cannot read the browser settings: {error}");
            return;
        }
    };
    let urls = start_urls(addr, &start, |slug| match db.preset(slug) {
        Ok(preset) => preset.is_some(),
        Err(error) => {
            tracing::warn!("cannot look up preset {slug}: {error}");
            false
        }
    });
    drop(db);
    if urls.is_empty() {
        return;
    }
    std::thread::spawn(move || {
        for (index, url) in urls.into_iter().enumerate() {
            if index > 0 {
                std::thread::sleep(PAUSE_BETWEEN_PAGES);
            }
            open(url);
        }
    });
}

#[derive(Clone)]
pub struct BrowserState {
    pub auth: Auth,
    pub db: Arc<Mutex<Database>>,
}

pub fn router(state: BrowserState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<BrowserState> {
    OpenApiRouter::new().routes(routes!(settings, set_settings))
}

/// A page that opens after the start, told apart by `kind`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[schema(as = BrowserTarget)]
enum TargetDto {
    /// The start page.
    Home,
    /// A preset of a race view.
    Preset {
        /// The preset's slug.
        slug: String,
    },
}

/// What the service opens in a browser on its own machine once it has
/// started: every target once, in this order; an empty list opens
/// nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = BrowserSettings)]
struct BrowserSettingsDto {
    /// The pages to open, in this order: the start page (`home`) or a
    /// preset (`preset` with its `slug`).
    open: Vec<TargetDto>,
}

impl From<BrowserStart> for BrowserSettingsDto {
    fn from(start: BrowserStart) -> Self {
        let open = start
            .targets()
            .iter()
            .map(|target| match target {
                BrowserTarget::Home => TargetDto::Home,
                BrowserTarget::Preset(slug) => TargetDto::Preset { slug: slug.clone() },
            })
            .collect();
        BrowserSettingsDto { open }
    }
}

impl From<BrowserSettingsDto> for BrowserStart {
    fn from(settings: BrowserSettingsDto) -> Self {
        BrowserStart::new(settings.open.into_iter().map(|target| match target {
            TargetDto::Home => BrowserTarget::Home,
            TargetDto::Preset { slug } => BrowserTarget::Preset(slug),
        }))
    }
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

/// Runs `work` on the database where it may block, for administrators
/// only.
async fn as_admin<T: Send + 'static>(
    state: &BrowserState,
    headers: &HeaderMap,
    work: impl FnOnce(&mut Database) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let auth = state.auth.clone();
    let db = state.db.clone();
    let token = credential(headers);
    let result = tokio::task::spawn_blocking(move || {
        auth.require_role(token.as_deref(), Role::Admin)?;
        let mut db = db.lock_or_recover();
        work(&mut db)
    })
    .await;
    result.unwrap_or_else(|error| Err(internal(error)))
}

/// Read the browser settings
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/settings/browser",
    tag = "settings",
    operation_id = "getBrowserSettings",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The settings", body = BrowserSettingsDto),
        NeedsLogin,
    )
)]
async fn settings(
    State(state): State<BrowserState>,
    headers: HeaderMap,
) -> ApiResult<Json<BrowserSettingsDto>> {
    as_admin(&state, &headers, |db| {
        let start = db.browser_start().map_err(internal)?;
        Ok(Json(start.into()))
    })
    .await
}

/// Change the browser settings
///
/// What opens after the next start; every preset must exist. A target
/// given twice opens once. A preset deleted later stays in the list and is
/// skipped at the start.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/settings/browser",
    tag = "settings",
    operation_id = "setBrowserSettings",
    extensions(("x-stability" = json!("experimental"))),
    request_body = BrowserSettingsDto,
    responses(
        (status = OK, description = "The settings as saved", body = BrowserSettingsDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = NOT_FOUND, description = "No such preset (`unknown_preset`)"),
        NeedsLogin,
    )
)]
async fn set_settings(
    State(state): State<BrowserState>,
    headers: HeaderMap,
    body: Result<Json<BrowserSettingsDto>, JsonRejection>,
) -> ApiResult<Json<BrowserSettingsDto>> {
    let Json(body) = body?;
    let start = BrowserStart::from(body);
    as_admin(&state, &headers, move |db| {
        for target in start.targets() {
            if let BrowserTarget::Preset(slug) = target
                && db.preset(slug).map_err(internal)?.is_none()
            {
                return Err(ApiError::Code(ErrorCode::UnknownPreset));
            }
        }
        db.set_browser_start(&start).map_err(internal)?;
        Ok(Json(start.into()))
    })
    .await
}

#[cfg(test)]
mod tests {
    use axum::Router;

    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};
    use slotpilot_store::PresetInput;

    use super::*;
    use crate::test_support;

    /// The routes as the service serves them.
    fn router(state: BrowserState) -> Router {
        super::router(state).split_for_parts().0
    }

    fn addr(text: &str) -> SocketAddr {
        text.parse().unwrap()
    }

    #[test]
    fn the_start_page_and_presets_open_on_this_machine() {
        let any = addr("0.0.0.0:8080");
        assert_eq!(
            start_urls(any, &BrowserStart::nothing(), |_| true),
            Vec::<String>::new()
        );
        let tv = || BrowserTarget::Preset("tv-wohnzimmer".to_owned());
        let tower = || BrowserTarget::Preset("tower".to_owned());
        assert_eq!(
            start_urls(
                any,
                &BrowserStart::new([BrowserTarget::Home, tv(), tower()]),
                |_| true
            ),
            [
                "http://localhost:8080/",
                "http://localhost:8080/preset/tv-wohnzimmer",
                "http://localhost:8080/preset/tower",
            ]
        );
    }

    #[test]
    fn a_preset_deleted_since_is_skipped() {
        let any = addr("0.0.0.0:8080");
        let start = BrowserStart::new([
            BrowserTarget::Preset("gone".to_owned()),
            BrowserTarget::Preset("tower".to_owned()),
        ]);
        assert_eq!(
            start_urls(any, &start, |slug| slug != "gone"),
            ["http://localhost:8080/preset/tower"]
        );
        let only_gone = BrowserStart::new([BrowserTarget::Preset("gone".to_owned())]);
        assert!(start_urls(any, &only_gone, |_| false).is_empty());
    }

    #[test]
    fn the_address_follows_where_the_service_listens() {
        let home = BrowserTarget::Home;
        assert_eq!(
            target_url(addr("[::]:9000"), &home),
            "http://localhost:9000/"
        );
        assert_eq!(
            target_url(addr("127.0.0.1:8080"), &home),
            "http://127.0.0.1:8080/"
        );
        assert_eq!(
            target_url(addr("192.168.1.20:8080"), &home),
            "http://192.168.1.20:8080/"
        );
        assert_eq!(target_url(addr("[::1]:8080"), &home), "http://[::1]:8080/");
    }

    struct Fixture {
        service: Router,
        admin: String,
        race_control: String,
    }

    fn fixture() -> Fixture {
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let auth = Auth::shared(db.clone());
        let admin = auth.setup("Anna", "anna-password").unwrap().token;
        auth.create_user(Some(&admin), "Bert", "bert-password", Role::RaceControl)
            .unwrap();
        let race_control = auth
            .login("Bert", "bert-password", "127.0.0.1".parse().unwrap())
            .unwrap()
            .token;
        for name in ["TV Wohnzimmer", "Tower"] {
            db.lock()
                .unwrap()
                .create_preset(&PresetInput {
                    name: name.to_owned(),
                    ..PresetInput::default()
                })
                .unwrap();
        }
        Fixture {
            service: router(BrowserState { auth, db }),
            admin,
            race_control,
        }
    }

    impl Fixture {
        async fn call(
            &self,
            method: Method,
            token: Option<&str>,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            test_support::call(&self.service, method, "/api/settings/browser", token, body).await
        }
    }

    #[tokio::test]
    async fn admins_choose_what_opens_after_the_start() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let (status, body) = f.call(Method::GET, admin, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, json!({"open": [{"kind": "home"}]}));

        let home = json!({"kind": "home"});
        let tv = json!({"kind": "preset", "slug": "tv-wohnzimmer"});
        let tower = json!({"kind": "preset", "slug": "tower"});
        for choice in [
            json!({"open": [tv]}),
            json!({"open": [home, tv, tower]}),
            json!({"open": []}),
            json!({"open": [home]}),
        ] {
            let (status, body) = f.call(Method::PUT, admin, Some(choice.clone())).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(body, choice);
            let (_, body) = f.call(Method::GET, admin, None).await;
            assert_eq!(body, choice);
        }
    }

    #[tokio::test]
    async fn a_target_given_twice_opens_once() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let home = json!({"kind": "home"});
        let tv = json!({"kind": "preset", "slug": "tv-wohnzimmer"});
        let (status, body) = f
            .call(
                Method::PUT,
                admin,
                Some(json!({"open": [tv, home, tv, home]})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, json!({"open": [tv, home]}));
    }

    #[tokio::test]
    async fn every_preset_must_exist() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let (status, body) = f
            .call(
                Method::PUT,
                admin,
                Some(json!({"open": [
                    {"kind": "home"},
                    {"kind": "preset", "slug": "gone"},
                ]})),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, test_support::problem_named("unknown_preset"));
        for wrong in [
            json!({}),
            json!({"open": "home"}),
            json!({"open": [{"kind": "preset"}]}),
            json!({"open": [{"kind": "window"}]}),
            json!({"open": [{"kind": "preset", "slug": "tower", "name": "Tower"}]}),
            json!({"open": [], "preset": null}),
        ] {
            let (status, _) = f.call(Method::PUT, admin, Some(wrong.clone())).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
        }
        let (_, body) = f.call(Method::GET, admin, None).await;
        assert_eq!(body, json!({"open": [{"kind": "home"}]}));
    }

    #[tokio::test]
    async fn only_administrators_see_and_change_it() {
        let f = fixture();
        let home = json!({"open": [{"kind": "home"}]});
        let (status, _) = f.call(Method::GET, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, _) = f.call(Method::PUT, None, Some(home.clone())).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let race_control = Some(f.race_control.as_str());
        let (status, _) = f.call(Method::GET, race_control, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = f.call(Method::PUT, race_control, Some(home)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn answers_match_the_specification() {
        let f = fixture();
        let (_, body) = f.call(Method::GET, Some(f.admin.as_str()), None).await;
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/BrowserSettings"}),
            &body,
        );
    }
}
