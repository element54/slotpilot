//! Opening a browser on the service machine once the service has started,
//! as the administrators chose on the browser settings page: nothing, the
//! start page, or a saved preset of a race view. The choice is kept in the
//! database ([`BrowserStart`]); `--no-browser` on the command line skips
//! it. The browser is the system's default, opened by its own program
//! (`xdg-open`, `open`, or the URL handler on Windows); where there is
//! none, e.g. a machine without a display, the service only logs it.
//!
//! `GET` and `PUT /api/settings/browser` read and change the choice, for
//! administrators only; `ui/src/lib/api.ts` mirrors them.

use std::net::{IpAddr, SocketAddr};
use std::process::Command;
use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::HeaderMap;
use axum::middleware;
use serde::{Deserialize, Serialize};
use slotpilot_store::{BrowserStart, Database, Role};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, same_origin_only, session_token};
use crate::auth::Auth;
use crate::openapi::NeedsLogin;

/// The address of the service as a browser on the same machine reaches
/// it: `localhost` if it listens on every address.
fn base_url(addr: SocketAddr) -> String {
    let port = addr.port();
    match addr.ip() {
        ip if ip.is_unspecified() => format!("http://localhost:{port}"),
        IpAddr::V4(ip) => format!("http://{ip}:{port}"),
        IpAddr::V6(ip) => format!("http://[{ip}]:{port}"),
    }
}

/// The page to open for `start`, if any. A preset that no longer exists
/// (`preset_exists` false) opens the start page instead.
pub fn start_url(addr: SocketAddr, start: &BrowserStart, preset_exists: bool) -> Option<String> {
    let base = base_url(addr);
    match start {
        BrowserStart::Off => None,
        BrowserStart::Preset(slug) if preset_exists => Some(format!("{base}/preset/{slug}")),
        BrowserStart::Home | BrowserStart::Preset(_) => Some(format!("{base}/")),
    }
}

/// The program and arguments that open `url` in the default browser on
/// the system `os` (as `std::env::consts::OS` names it).
fn opener(os: &str, url: &str) -> (&'static str, Vec<String>) {
    match os {
        "windows" => (
            "rundll32",
            vec!["url.dll,FileProtocolHandler".to_owned(), url.to_owned()],
        ),
        "macos" => ("open", vec![url.to_owned()]),
        _ => ("xdg-open", vec![url.to_owned()]),
    }
}

/// Opens `url` in the default browser, in the background; a failure is
/// only logged, since the service runs fine without it.
fn open(url: String) {
    std::thread::spawn(move || {
        let (program, args) = opener(std::env::consts::OS, &url);
        match Command::new(program).args(&args).status() {
            Ok(status) if status.success() => tracing::info!("opened {url} in the browser"),
            Ok(status) => tracing::warn!("cannot open {url} in the browser: {program} {status}"),
            Err(error) => tracing::warn!("cannot open {url} in the browser: {program}: {error}"),
        }
    });
}

/// Opens what the browser settings ask for, once the service listens on
/// `addr`.
pub fn open_at_start(addr: SocketAddr, db: &Arc<Mutex<Database>>) {
    let db = db.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let start = match db.browser_start() {
        Ok(start) => start,
        Err(error) => {
            tracing::warn!("cannot read the browser settings: {error}");
            return;
        }
    };
    let preset_exists = match &start {
        BrowserStart::Preset(slug) => match db.preset(slug) {
            Ok(preset) => preset.is_some(),
            Err(error) => {
                tracing::warn!("cannot look up preset {slug}: {error}");
                false
            }
        },
        _ => false,
    };
    drop(db);
    if let BrowserStart::Preset(slug) = &start
        && !preset_exists
    {
        tracing::warn!("the preset {slug} to open is gone; opening the start page");
    }
    if let Some(url) = start_url(addr, &start, preset_exists) {
        open(url);
    }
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

/// What opens after the start, as the browsers see and send it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = BrowserOpen)]
enum OpenDto {
    /// Nothing.
    Off,
    /// The start page.
    Home,
    /// A preset of a race view.
    Preset,
}

/// What the service opens in a browser on its own machine once it has
/// started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = BrowserSettings)]
struct BrowserSettingsDto {
    open: OpenDto,
    /// The preset's slug, with `open: preset`.
    #[serde(default)]
    preset: Option<String>,
}

impl From<BrowserStart> for BrowserSettingsDto {
    fn from(start: BrowserStart) -> Self {
        let (open, preset) = match start {
            BrowserStart::Off => (OpenDto::Off, None),
            BrowserStart::Home => (OpenDto::Home, None),
            BrowserStart::Preset(slug) => (OpenDto::Preset, Some(slug)),
        };
        BrowserSettingsDto { open, preset }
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
    let token = session_token(headers);
    let result = tokio::task::spawn_blocking(move || {
        auth.require_role(token.as_deref(), Role::Admin)?;
        let mut db = db.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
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
/// What opens after the next start; a preset must exist.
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
        (status = BAD_REQUEST, description = "Not the expected JSON, or `preset` given without \
                                              `open: preset` or missing with it \
                                              (`bad_request`)"),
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
    let start = match (body.open, body.preset) {
        (OpenDto::Off, None) => BrowserStart::Off,
        (OpenDto::Home, None) => BrowserStart::Home,
        (OpenDto::Preset, Some(slug)) => BrowserStart::Preset(slug),
        _ => return Err(ApiError::Code(ErrorCode::BadRequest)),
    };
    as_admin(&state, &headers, move |db| {
        if let BrowserStart::Preset(slug) = &start
            && db.preset(slug).map_err(internal)?.is_none()
        {
            return Err(ApiError::Code(ErrorCode::UnknownPreset));
        }
        db.set_browser_start(&start).map_err(internal)?;
        Ok(Json(start.into()))
    })
    .await
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::extract::Request;
    use axum::http::{Method, StatusCode, header};
    use serde_json::{Value, json};
    use slotpilot_store::PresetInput;
    use tower::ServiceExt;

    use super::*;

    /// The routes as the service serves them.
    fn router(state: BrowserState) -> Router {
        super::router(state).split_for_parts().0
    }
    use crate::api::SESSION_COOKIE;

    fn addr(text: &str) -> SocketAddr {
        text.parse().unwrap()
    }

    #[test]
    fn the_start_page_or_a_preset_opens_on_this_machine() {
        let any = addr("0.0.0.0:8080");
        assert_eq!(start_url(any, &BrowserStart::Off, false), None);
        assert_eq!(
            start_url(any, &BrowserStart::Home, false).as_deref(),
            Some("http://localhost:8080/")
        );
        let tv = BrowserStart::Preset("tv-wohnzimmer".to_owned());
        assert_eq!(
            start_url(any, &tv, true).as_deref(),
            Some("http://localhost:8080/preset/tv-wohnzimmer")
        );
        // A preset deleted since: the start page.
        assert_eq!(
            start_url(any, &tv, false).as_deref(),
            Some("http://localhost:8080/")
        );
    }

    #[test]
    fn the_address_follows_where_the_service_listens() {
        let home = BrowserStart::Home;
        assert_eq!(
            start_url(addr("[::]:9000"), &home, false).as_deref(),
            Some("http://localhost:9000/")
        );
        assert_eq!(
            start_url(addr("127.0.0.1:8080"), &home, false).as_deref(),
            Some("http://127.0.0.1:8080/")
        );
        assert_eq!(
            start_url(addr("192.168.1.20:8080"), &home, false).as_deref(),
            Some("http://192.168.1.20:8080/")
        );
        assert_eq!(
            start_url(addr("[::1]:8080"), &home, false).as_deref(),
            Some("http://[::1]:8080/")
        );
    }

    #[test]
    fn each_system_opens_its_default_browser() {
        let url = "http://localhost:8080/";
        assert_eq!(opener("linux", url), ("xdg-open", vec![url.to_owned()]));
        assert_eq!(opener("macos", url), ("open", vec![url.to_owned()]));
        assert_eq!(
            opener("windows", url),
            (
                "rundll32",
                vec!["url.dll,FileProtocolHandler".to_owned(), url.to_owned()]
            )
        );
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
        db.lock()
            .unwrap()
            .create_preset(&PresetInput {
                name: "TV Wohnzimmer".to_owned(),
                settings: serde_json::Map::new(),
            })
            .unwrap();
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
            let mut request = Request::builder()
                .method(method)
                .uri("/api/settings/browser")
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
    async fn admins_choose_what_opens_after_the_start() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let (status, body) = f.call(Method::GET, admin, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, json!({"open": "off", "preset": null}));

        for choice in [
            json!({"open": "home", "preset": null}),
            json!({"open": "preset", "preset": "tv-wohnzimmer"}),
            json!({"open": "off", "preset": null}),
        ] {
            let (status, body) = f.call(Method::PUT, admin, Some(choice.clone())).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(body, choice);
            let (_, body) = f.call(Method::GET, admin, None).await;
            assert_eq!(body, choice);
        }
    }

    #[tokio::test]
    async fn a_preset_must_exist_and_go_with_its_choice() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let (status, body) = f
            .call(
                Method::PUT,
                admin,
                Some(json!({"open": "preset", "preset": "gone"})),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, json!({"error": "unknown_preset"}));
        for wrong in [
            json!({"open": "preset"}),
            json!({"open": "home", "preset": "tv-wohnzimmer"}),
            json!({"open": "window"}),
        ] {
            let (status, _) = f.call(Method::PUT, admin, Some(wrong.clone())).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
        }
        let (_, body) = f.call(Method::GET, admin, None).await;
        assert_eq!(body["open"], "off");
    }

    #[tokio::test]
    async fn only_administrators_see_and_change_it() {
        let f = fixture();
        let home = json!({"open": "home"});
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
