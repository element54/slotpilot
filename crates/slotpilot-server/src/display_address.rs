//! The address displays and phones reach the service at, for the links and
//! QR codes of race views and presets and for the tray's menu: either fixed
//! by administrators on the network settings page (kept as the
//! `display_address` setting), or worked out on demand from the address the
//! service listens on and the machine's network interfaces
//! (`slotpilot_control::lan`), since the network may change while it runs.
//!
//! `GET /api/display-address` gives the address that applies to anyone;
//! `GET` and `PUT /api/settings/display-address` read and change the
//! setting, for administrators only.

use std::sync::{Arc, Mutex};

use axum::Json;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::HeaderMap;
use axum::middleware;
use serde::{Deserialize, Serialize};
use slotpilot_control::lan::Reach;
use slotpilot_core::LockExt;
use slotpilot_store::{Database, DbError, Role};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::auth::Auth;
use crate::cors::normalize_origin;
use crate::openapi::NeedsLogin;

/// Where other devices on the network reach the service as the network is
/// right now.
pub type ReachNow = Arc<dyn Fn() -> Reach + Send + Sync>;

/// Called after administrators changed the setting.
pub type Changed = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
pub struct DisplayAddressState {
    pub auth: Auth,
    pub db: Arc<Mutex<Database>>,
    pub reach: ReachNow,
    pub changed: Changed,
}

pub fn router(state: DisplayAddressState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<DisplayAddressState> {
    OpenApiRouter::new()
        .routes(routes!(display_address))
        .routes(routes!(settings, set_settings))
}

/// `text` as an address for displays: `http://` or `https://` (`http://`
/// if it names none), a host name or IP address and maybe a port, nothing
/// else; in the form browsers show it (lower case, no default port, no `/`
/// at the end). `None` if it is not such an address.
pub fn normalize_display_address(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if text.contains("://") {
        normalize_origin(text)
    } else {
        normalize_origin(&format!("http://{text}"))
    }
}

/// Where displays reach the service: the address fixed, else the one
/// worked out.
pub fn resolve(fixed: Option<String>, automatic: Reach) -> Reach {
    match fixed {
        Some(address) => Reach::At(address),
        None => automatic,
    }
}

/// Where displays reach the service as `db` and the network say now.
pub fn current(db: &Mutex<Database>, reach: &ReachNow) -> Result<Reach, DbError> {
    let fixed = db.lock_or_recover().display_address()?;
    Ok(resolve(fixed, reach()))
}

/// Tells `report` where displays reach the service whenever that changes
/// from `told`, what it was told last: looked at when `changed` is
/// notified (administrators changed the setting) and every `every`, since
/// the network changes unannounced.
pub async fn follow(
    db: Arc<Mutex<Database>>,
    reach: ReachNow,
    changed: Arc<tokio::sync::Notify>,
    every: std::time::Duration,
    told: Option<Reach>,
    report: impl Fn(Reach),
) {
    let mut told = told;
    loop {
        tokio::select! {
            () = changed.notified() => {}
            () = tokio::time::sleep(every) => {}
        }
        let (db, reach) = (db.clone(), reach.clone());
        match tokio::task::spawn_blocking(move || current(&db, &reach)).await {
            Ok(Ok(now)) => {
                if told.as_ref() != Some(&now) {
                    report(now.clone());
                    told = Some(now);
                }
            }
            Ok(Err(error)) => tracing::warn!("cannot read the address for displays: {error}"),
            Err(error) => tracing::warn!("cannot work out the address for displays: {error}"),
        }
    }
}

/// Where the address applies from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = DisplayAddressSource)]
enum SourceDto {
    /// Fixed by administrators.
    Fixed,
    /// Worked out by the service from where it listens and the network.
    Automatic,
}

/// Why the service found no address other devices reach it at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = NoDisplayAddress)]
enum WhyNoneDto {
    /// The machine has no address on a network.
    NoNetwork,
    /// The service listens for its own machine only (`127.0.0.1`).
    LocalOnly,
}

/// The address worked out, or why there is none.
fn worked_out(reach: Reach) -> (Option<String>, Option<WhyNoneDto>) {
    match reach {
        Reach::At(address) => (Some(address), None),
        Reach::NoNetwork => (None, Some(WhyNoneDto::NoNetwork)),
        Reach::LocalOnly => (None, Some(WhyNoneDto::LocalOnly)),
    }
}

/// The address displays and phones reach the service at, for links and QR
/// codes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = DisplayAddress)]
struct DisplayAddressDto {
    /// E.g. `http://192.168.1.20:8080`, without a `/` at the end; `null`
    /// if the service found none.
    #[schema(required = true)]
    address: Option<String>,
    source: SourceDto,
    /// Why there is no address; only without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    reason: Option<WhyNoneDto>,
}

/// The address the service works out by itself right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = AutomaticDisplayAddress)]
struct AutomaticDto {
    /// `null` if the service found none.
    #[schema(required = true)]
    address: Option<String>,
    /// Why there is no address; only without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    reason: Option<WhyNoneDto>,
}

/// The setting of the address for displays, with the address the service
/// would work out, to compare.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = DisplayAddressSettings)]
struct SettingsDto {
    /// The address fixed by administrators; `null`: worked out by the
    /// service.
    #[schema(required = true)]
    fixed: Option<String>,
    automatic: AutomaticDto,
}

/// The address for displays to keep.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = DisplayAddressInput)]
struct InputDto {
    /// `http://` or `https://`, a host name or IP address and maybe a port,
    /// e.g. `http://slotpilot.local:8080`; without a scheme `http://` is
    /// taken. Missing or `null`: worked out by the service.
    #[serde(default)]
    fixed: Option<String>,
}

fn internal(error: impl std::fmt::Display) -> ApiError {
    tracing::error!("{error}");
    ApiError::Code(ErrorCode::Internal)
}

fn settings_of(fixed: Option<String>, automatic: Reach) -> SettingsDto {
    let (address, reason) = worked_out(automatic);
    SettingsDto {
        fixed,
        automatic: AutomaticDto { address, reason },
    }
}

/// Runs `work` where it may block (the database, the network interfaces).
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| Err(internal(error)))
}

/// The address for displays
///
/// The address displays and phones reach the service at, for the links and
/// QR codes of race views and presets: the one administrators fixed, else
/// the one the service works out right now from the address it listens on
/// and the machine's network, which is `null` (with the reason) if it has
/// none other devices reach.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/display-address",
    tag = "presets",
    operation_id = "getDisplayAddress",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The address", body = DisplayAddressDto),
    )
)]
async fn display_address(
    State(state): State<DisplayAddressState>,
) -> ApiResult<Json<DisplayAddressDto>> {
    blocking(move || {
        let fixed = state.db.lock_or_recover().display_address();
        let answer = match fixed.map_err(internal)? {
            Some(address) => DisplayAddressDto {
                address: Some(address),
                source: SourceDto::Fixed,
                reason: None,
            },
            None => {
                let (address, reason) = worked_out((state.reach)());
                DisplayAddressDto {
                    address,
                    source: SourceDto::Automatic,
                    reason,
                }
            }
        };
        Ok(Json(answer))
    })
    .await
}

/// Read the address for displays
///
/// The address fixed, if any, and the one the service works out right now.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/settings/display-address",
    tag = "settings",
    operation_id = "getDisplayAddressSettings",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The setting", body = SettingsDto),
        NeedsLogin,
    )
)]
async fn settings(
    State(state): State<DisplayAddressState>,
    headers: HeaderMap,
) -> ApiResult<Json<SettingsDto>> {
    let token = credential(&headers);
    blocking(move || {
        state.auth.require_role(token.as_deref(), Role::Admin)?;
        let fixed = state
            .db
            .lock_or_recover()
            .display_address()
            .map_err(internal)?;
        Ok(Json(settings_of(fixed, (state.reach)())))
    })
    .await
}

/// Change the address for displays
///
/// Fixes the address displays and phones reach the service at, or with
/// `null` leaves it to the service again. The address is kept as browsers
/// show it.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/settings/display-address",
    tag = "settings",
    operation_id = "setDisplayAddressSettings",
    extensions(("x-stability" = json!("experimental"))),
    request_body = InputDto,
    responses(
        (status = OK, description = "The setting as saved", body = SettingsDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or not an \
                                              address of `http://` or `https://`, a host and \
                                              maybe a port (`invalid_display_address`)"),
        NeedsLogin,
    )
)]
async fn set_settings(
    State(state): State<DisplayAddressState>,
    headers: HeaderMap,
    body: Result<Json<InputDto>, JsonRejection>,
) -> ApiResult<Json<SettingsDto>> {
    let Json(body) = body?;
    let token = credential(&headers);
    let answer = blocking(move || {
        state.auth.require_role(token.as_deref(), Role::Admin)?;
        let fixed = match body.fixed {
            None => None,
            Some(text) => Some(
                normalize_display_address(&text)
                    .ok_or(ApiError::Code(ErrorCode::InvalidDisplayAddress))?,
            ),
        };
        state
            .db
            .lock_or_recover()
            .set_display_address(fixed.as_deref())
            .map_err(internal)?;
        (state.changed)();
        Ok(Json(settings_of(fixed, (state.reach)())))
    })
    .await?;
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::Router;
    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};

    use super::*;
    use crate::test_support;

    #[test]
    fn an_address_is_a_scheme_a_host_and_maybe_a_port() {
        for (text, address) in [
            ("http://192.168.1.20:8080", "http://192.168.1.20:8080"),
            (
                " HTTP://SlotPilot.local:8080/ ",
                "http://slotpilot.local:8080",
            ),
            ("https://rennbahn.example", "https://rennbahn.example"),
            ("http://192.168.1.20:80", "http://192.168.1.20"),
            ("http://[fe80::1]:8080", "http://[fe80::1]:8080"),
            // Without a scheme: plain HTTP, as the service serves.
            ("192.168.1.20:8080", "http://192.168.1.20:8080"),
            ("slotpilot.local", "http://slotpilot.local"),
        ] {
            assert_eq!(
                normalize_display_address(text).as_deref(),
                Some(address),
                "{text}"
            );
        }
        for text in [
            "",
            "  ",
            "ftp://192.168.1.20",
            "http://192.168.1.20:8080/view",
            "http://192.168.1.20:8080?x=1",
            "http://user@192.168.1.20",
            "http://192.168.1.20:99999",
            "http://",
            "http://slot pilot",
        ] {
            assert_eq!(normalize_display_address(text), None, "{text}");
        }
    }

    #[test]
    fn a_fixed_address_wins_over_the_one_worked_out() {
        let fixed = Some("http://slotpilot.local:8080".to_owned());
        assert_eq!(
            resolve(fixed.clone(), Reach::LocalOnly),
            Reach::At("http://slotpilot.local:8080".into())
        );
        assert_eq!(
            resolve(fixed, Reach::At("http://10.0.0.5:8080".into())),
            Reach::At("http://slotpilot.local:8080".into())
        );
        assert_eq!(resolve(None, Reach::NoNetwork), Reach::NoNetwork);
    }

    #[tokio::test]
    async fn the_supervisor_hears_of_each_change() {
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let network = Arc::new(Mutex::new(Reach::LocalOnly));
        let reach: ReachNow = {
            let network = network.clone();
            Arc::new(move || network.lock_or_recover().clone())
        };
        let changed = Arc::new(tokio::sync::Notify::new());
        let (told, mut heard) = tokio::sync::mpsc::unbounded_channel();
        let every = std::time::Duration::from_millis(20);
        let first = current(&db, &reach).unwrap();
        assert_eq!(first, Reach::LocalOnly);
        tokio::spawn(follow(
            db.clone(),
            reach,
            changed.clone(),
            every,
            Some(first),
            move |reach| told.send(reach).unwrap(),
        ));

        // A setting changed: at once.
        db.lock_or_recover()
            .set_display_address(Some("http://slotpilot.local"))
            .unwrap();
        changed.notify_one();
        assert_eq!(
            heard.recv().await,
            Some(Reach::At("http://slotpilot.local".into()))
        );
        // The network: at the next look. Nothing while the fixed address
        // stays what applies.
        *network.lock_or_recover() = Reach::At("http://10.0.0.5:8080".into());
        tokio::time::sleep(every * 5).await;
        assert!(heard.try_recv().is_err());
        db.lock_or_recover().set_display_address(None).unwrap();
        assert_eq!(
            heard.recv().await,
            Some(Reach::At("http://10.0.0.5:8080".into()))
        );
    }

    struct Fixture {
        service: Router,
        db: Arc<Mutex<Database>>,
        admin: String,
        race_control: String,
        reach: Arc<Mutex<Reach>>,
        changes: Arc<AtomicUsize>,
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
        let reach = Arc::new(Mutex::new(Reach::At("http://192.168.1.20:8080".into())));
        let changes = Arc::new(AtomicUsize::new(0));
        let state = DisplayAddressState {
            auth,
            db: db.clone(),
            reach: {
                let reach = reach.clone();
                Arc::new(move || reach.lock_or_recover().clone())
            },
            changed: {
                let changes = changes.clone();
                Arc::new(move || {
                    changes.fetch_add(1, Ordering::SeqCst);
                })
            },
        };
        Fixture {
            service: router(state).split_for_parts().0,
            db,
            admin,
            race_control,
            reach,
            changes,
        }
    }

    const SETTINGS: &str = "/api/settings/display-address";

    impl Fixture {
        async fn call(
            &self,
            method: Method,
            path: &str,
            token: Option<&str>,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            test_support::call(&self.service, method, path, token, body).await
        }

        async fn public(&self) -> Value {
            let (status, body) = self
                .call(Method::GET, "/api/display-address", None, None)
                .await;
            assert_eq!(status, StatusCode::OK);
            body
        }

        async fn set(&self, body: Value) -> (StatusCode, Value) {
            self.call(Method::PUT, SETTINGS, Some(&self.admin), Some(body))
                .await
        }
    }

    #[tokio::test]
    async fn anyone_reads_the_address_worked_out_or_fixed() {
        let f = fixture();
        assert_eq!(
            f.public().await,
            json!({"address": "http://192.168.1.20:8080", "source": "automatic"})
        );
        // The network changed meanwhile.
        *f.reach.lock_or_recover() = Reach::LocalOnly;
        assert_eq!(
            f.public().await,
            json!({"address": null, "source": "automatic", "reason": "local_only"})
        );
        *f.reach.lock_or_recover() = Reach::NoNetwork;
        assert_eq!(f.public().await["reason"], "no_network");

        let (status, _) = f.set(json!({"fixed": "slotpilot.local:8080"})).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            f.public().await,
            json!({"address": "http://slotpilot.local:8080", "source": "fixed"})
        );
    }

    #[tokio::test]
    async fn admins_fix_the_address_or_leave_it_to_the_service() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let (status, body) = f.call(Method::GET, SETTINGS, admin, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            json!({"fixed": null, "automatic": {"address": "http://192.168.1.20:8080"}})
        );

        let (status, body) = f
            .set(json!({"fixed": "HTTP://SlotPilot.local:8080/"}))
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["fixed"], "http://slotpilot.local:8080");
        assert_eq!(body["automatic"]["address"], "http://192.168.1.20:8080");
        assert_eq!(
            f.db.lock_or_recover().display_address().unwrap().as_deref(),
            Some("http://slotpilot.local:8080")
        );
        assert_eq!(f.changes.load(Ordering::SeqCst), 1);

        *f.reach.lock_or_recover() = Reach::NoNetwork;
        let (status, body) = f.set(json!({"fixed": null})).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            json!({"fixed": null, "automatic": {"address": null, "reason": "no_network"}})
        );
        assert_eq!(f.db.lock_or_recover().display_address().unwrap(), None);
        let (_, body) = f.set(json!({})).await;
        assert_eq!(body["fixed"], Value::Null);
        assert_eq!(f.changes.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn a_wrong_address_is_refused_and_changes_nothing() {
        let f = fixture();
        f.set(json!({"fixed": "http://192.168.1.20:8080"})).await;
        for wrong in ["", "http://192.168.1.20:8080/view", "ftp://track"] {
            let (status, body) = f.set(json!({"fixed": wrong})).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
            assert_eq!(body, test_support::problem_named("invalid_display_address"));
        }
        let (status, body) = f.set(json!({"fixed": 8080})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body, test_support::problem_named("bad_request"));
        assert_eq!(f.public().await["address"], "http://192.168.1.20:8080");
        assert_eq!(f.changes.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn only_administrators_see_and_change_the_setting() {
        let f = fixture();
        let fixed = json!({"fixed": "http://192.168.1.20:8080"});
        let (status, _) = f.call(Method::GET, SETTINGS, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, _) = f
            .call(Method::PUT, SETTINGS, None, Some(fixed.clone()))
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let race_control = Some(f.race_control.as_str());
        let (status, _) = f.call(Method::GET, SETTINGS, race_control, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = f
            .call(Method::PUT, SETTINGS, race_control, Some(fixed))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(f.changes.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn answers_match_the_specification() {
        let f = fixture();
        let address = json!({"$ref": "#/components/schemas/DisplayAddress"});
        let settings = json!({"$ref": "#/components/schemas/DisplayAddressSettings"});
        crate::openapi::assert_matches(address.clone(), &f.public().await);
        let admin = Some(f.admin.as_str());
        let (_, body) = f.call(Method::GET, SETTINGS, admin, None).await;
        crate::openapi::assert_matches(settings.clone(), &body);

        *f.reach.lock_or_recover() = Reach::LocalOnly;
        crate::openapi::assert_matches(address.clone(), &f.public().await);
        let (_, body) = f.set(json!({"fixed": "http://slotpilot.local"})).await;
        crate::openapi::assert_matches(settings, &body);
        crate::openapi::assert_matches(address, &f.public().await);
    }
}
