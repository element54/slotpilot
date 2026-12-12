//! The JSON HTTP API under `/api/controller` for the page that shows the
//! OSRP device of the chosen track profile: what it is, its settings as it
//! describes them, changing them and restarting the device. Nothing
//! changes while a run is under way or the start lights count down.
//! `ui/src/lib/api.ts` mirrors it.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use serde::{Deserialize, Serialize};
use slotpilot_cc_osrp::settings::{Kind, Setting};
use slotpilot_cc_osrp::{OsrpController, RequestError, SettingsError, Transport, message};
use slotpilot_store::Role;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::App;
use crate::auth::Auth;
use crate::openapi::NeedsLogin;
use crate::protocol::ControllerKind;

/// How long `INFO` may take when the page asks.
const INFO_WAIT: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub struct ControllerState {
    pub auth: Auth,
    pub app: App,
}

pub fn router(state: ControllerState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<ControllerState> {
    OpenApiRouter::new()
        .routes(routes!(get_controller))
        .routes(routes!(change_settings))
        .routes(routes!(restart))
}

/// Runs `work` where it may block, after checking the login's role.
async fn with_role<T: Send + 'static>(
    state: &ControllerState,
    headers: &HeaderMap,
    role: Role,
    work: impl FnOnce(&ControllerState) -> Result<T, ApiError> + Send + 'static,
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

/// The controller the chosen track profile names, and its OSRP device if
/// one is connected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ControllerPage)]
pub struct ControllerPageDto {
    pub kind: ControllerKind,
    /// The OSRP device connected for the chosen track profile; `null` for
    /// another kind of controller or while none is connected.
    #[schema(required = true)]
    pub device: Option<OsrpDeviceDto>,
    /// Whether settings may change and the device may restart now: only in
    /// setup, never while a run is under way or the start lights count
    /// down.
    pub may_change: bool,
}

/// How the service is connected to the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TransportDto {
    Serial,
    Tcp,
    Ble,
}

/// What an OSRP device says about itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ControllerDevice)]
pub struct OsrpDeviceDto {
    pub uid: String,
    /// The name people gave it; empty for none.
    pub name: String,
    pub board: String,
    pub firmware: String,
    /// The OSRP version it speaks, `major.minor`.
    pub proto: String,
    /// The id of this start of the device.
    pub boot: String,
    #[schema(required = true)]
    pub transport: Option<TransportDto>,
    /// The serial port, for a device on one.
    #[schema(required = true)]
    pub port: Option<String>,
    /// The network address, for a device on the network.
    #[schema(required = true)]
    pub address: Option<String>,
    /// How many hosts greeted it since it started.
    pub conn: u32,
    /// Whether a host holds it now (this service, while connected).
    pub held: bool,
    /// Whether it is in the safe state (outputs at their safe level).
    pub safe: bool,
    /// The id of its configuration in force; `null` for none.
    #[schema(required = true)]
    pub cfg: Option<String>,
    /// The authentication methods it offers, e.g. `hmac`.
    #[schema(required = true)]
    pub auth: Option<String>,
    /// Its capabilities, as it reports them.
    pub capabilities: Vec<CapabilityDto>,
    /// Its settings, in the order it shows them; empty without the
    /// capability `settings`.
    pub settings: Vec<SettingDto>,
    /// Why the settings could not be read, if so.
    #[schema(required = true)]
    pub settings_error: Option<String>,
    /// How many times a setting changed at the device since the service
    /// connected.
    pub settings_changed: u64,
}

/// A capability of the device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ControllerCapability)]
pub struct CapabilityDto {
    pub name: String,
    /// Its `key=value` fields, e.g. `max=1048576`.
    pub fields: Vec<String>,
}

/// The type of a setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SettingType {
    Bool,
    Int,
    Enum,
    Set,
    Text,
    Secret,
    /// A type the service does not know: shown, never changed.
    Unknown,
}

/// A setting as the device describes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ControllerSetting)]
pub struct SettingDto {
    pub key: String,
    #[serde(rename = "type")]
    pub kind: SettingType,
    /// The device's name of the type, also for one the service does not
    /// know.
    pub type_name: String,
    /// For `int`: the least value.
    #[schema(required = true)]
    pub min: Option<i64>,
    /// For `int`: the greatest value; for `text` and `secret`: the most
    /// bytes.
    #[schema(required = true)]
    pub max: Option<i64>,
    /// For `int`: values go from `min` in steps of this.
    #[schema(required = true)]
    pub step: Option<i64>,
    /// For `int`: the unit, e.g. `ms`.
    #[schema(required = true)]
    pub unit: Option<String>,
    /// For `enum` and `set`: the choices.
    pub values: Vec<String>,
    /// The value stored; `null` for a secret, which is never shown.
    #[schema(required = true)]
    pub value: Option<String>,
    /// For a secret: whether none is stored.
    #[schema(required = true)]
    pub empty: Option<bool>,
    /// Changing it needs a proof with the device's key, which the service
    /// cannot give yet: shown read-only.
    pub auth: bool,
    /// A change takes effect only after a restart.
    pub restart: bool,
    /// The value stored waits for a restart.
    pub pending: bool,
    /// A heading it is shown under, in English.
    #[schema(required = true)]
    pub group: Option<String>,
    /// What it is called, in English.
    pub label: String,
    /// A sentence about it, in English.
    #[schema(required = true)]
    pub help: Option<String>,
}

impl SettingDto {
    fn of(setting: Setting) -> SettingDto {
        let mut dto = SettingDto {
            key: setting.key,
            kind: SettingType::Unknown,
            type_name: String::new(),
            min: None,
            max: None,
            step: None,
            unit: None,
            values: Vec::new(),
            value: setting.value,
            empty: setting.empty,
            auth: setting.auth,
            restart: setting.restart,
            pending: setting.pending,
            group: setting.group,
            label: setting.label,
            help: setting.help,
        };
        let (kind, name) = match setting.kind {
            Kind::Bool => (SettingType::Bool, "bool".to_owned()),
            Kind::Int {
                min,
                max,
                step,
                unit,
            } => {
                (dto.min, dto.max, dto.step, dto.unit) = (Some(min), Some(max), Some(step), unit);
                (SettingType::Int, "int".to_owned())
            }
            Kind::Enum { values } => {
                dto.values = values;
                (SettingType::Enum, "enum".to_owned())
            }
            Kind::Set { values } => {
                dto.values = values;
                (SettingType::Set, "set".to_owned())
            }
            Kind::Text { max } => {
                dto.max = Some(i64::from(max));
                (SettingType::Text, "text".to_owned())
            }
            Kind::Secret { max } => {
                dto.max = Some(i64::from(max));
                (SettingType::Secret, "secret".to_owned())
            }
            Kind::Unknown(name) => (SettingType::Unknown, name),
        };
        dto.kind = kind;
        dto.type_name = name;
        dto
    }
}

/// What the device says about itself. In setup it is asked afresh (`INFO`,
/// `SETTINGS`); while a run is under way or the start lights count down,
/// nothing is asked, so that no command stands between the race and its
/// outputs, and the settings read last are shown.
fn device_of(app: &App, osrp: &OsrpController, quiet: bool) -> OsrpDeviceDto {
    let hello = osrp.hello();
    let status = app.link().status();
    let info = (!quiet)
        .then(|| osrp.request(message::Command::Info, INFO_WAIT).ok())
        .flatten()
        .and_then(|answer| message::Info::from_fields(&answer.fields).ok());
    let (settings, settings_error) = if !osrp.has("settings") {
        (Vec::new(), None)
    } else if quiet {
        (osrp.known_settings().unwrap_or_default(), None)
    } else {
        match osrp.settings() {
            Ok(settings) => (settings, None),
            Err(e) => (Vec::new(), Some(e.to_string())),
        }
    };
    let settings: Vec<SettingDto> = settings.into_iter().map(SettingDto::of).collect();
    OsrpDeviceDto {
        uid: hello.uid.clone(),
        name: info
            .as_ref()
            .map_or(hello.name.clone(), |info| info.name.clone()),
        board: hello.board.clone(),
        firmware: hello.firmware.clone(),
        proto: format!("{}.{}", hello.proto.0, hello.proto.1),
        boot: hello.boot.clone(),
        transport: osrp.transport().map(|transport| match transport {
            Transport::Serial => TransportDto::Serial,
            Transport::Tcp => TransportDto::Tcp,
            Transport::Ble => TransportDto::Ble,
        }),
        port: status.port,
        address: status.address,
        conn: info.as_ref().map_or(hello.conn, |info| info.conn),
        held: info.as_ref().is_none_or(|info| info.held),
        safe: info.as_ref().map_or(osrp.safe(), |info| info.safe),
        cfg: hello.cfg.clone(),
        auth: hello.auth.clone(),
        capabilities: osrp
            .caps()
            .iter()
            .filter(|words| words.first().is_some_and(|w| w == "CAP") && words.len() > 1)
            .map(|words| CapabilityDto {
                name: words[1].clone(),
                fields: words[2..].to_vec(),
            })
            .collect(),
        settings,
        settings_error,
        settings_changed: osrp.settings_changed(),
    }
}

/// The controller and its OSRP device
///
/// The kind of controller the chosen track profile names and, while an
/// OSRP device is connected for it, what the device says about itself
/// (asked afresh with `INFO`), its capabilities and its settings (read
/// afresh). Reading disturbs no race.
///
/// Role: race control.
#[utoipa::path(
    get,
    path = "/api/controller",
    tag = "controller",
    operation_id = "getController",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The controller", body = ControllerPageDto),
        NeedsLogin,
    )
)]
async fn get_controller(
    State(state): State<ControllerState>,
    headers: HeaderMap,
) -> ApiResult<Json<ControllerPageDto>> {
    with_role(&state, &headers, Role::RaceControl, |state| {
        let app = &state.app;
        Ok(Json(ControllerPageDto {
            kind: app.link().status().kind,
            device: app
                .link()
                .osrp()
                .map(|osrp| device_of(app, &osrp, !app.waits_in_setup())),
            may_change: app.waits_in_setup(),
        }))
    })
    .await
}

/// Settings to change, by key: each value as typed (`0`/`1` for a
/// `bool`, choices joined by commas for a `set`).
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = SettingChanges)]
struct SettingChanges {
    changes: BTreeMap<String, String>,
}

/// What changing settings came to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = SettingsChanged)]
pub struct SettingsChanged {
    /// Some settings wait for a restart of the device.
    pub restart: bool,
}

/// The connected OSRP device, while nothing runs.
fn device_to_change(app: &App) -> Result<Arc<OsrpController>, ApiError> {
    if !app.waits_in_setup() {
        return Err(ApiError::Code(ErrorCode::NotInSetup));
    }
    app.link()
        .osrp()
        .ok_or(ApiError::Code(ErrorCode::NotConnected))
}

/// Asked right before each command goes to the device: a run may have
/// begun since the request came.
fn in_setup(app: &App) -> slotpilot_cc_osrp::device::Guard {
    let app = app.clone();
    Arc::new(move || app.waits_in_setup())
}

fn settings_error(error: SettingsError) -> ApiError {
    ApiError::Code(match error {
        SettingsError::Unsupported => ErrorCode::Unsupported,
        SettingsError::NoSuchSetting(_) => ErrorCode::UnknownSetting,
        SettingsError::Protected(_) => ErrorCode::SettingProtected,
        SettingsError::InsecureLink(_) => ErrorCode::InsecureLink,
        SettingsError::Value(..) => ErrorCode::InvalidSettingValue,
        SettingsError::NoKey => ErrorCode::SettingProtected,
        SettingsError::NotSerial => ErrorCode::InsecureLink,
        SettingsError::Missing(_) => ErrorCode::Unsupported,
        SettingsError::DeviceHasKey | SettingsError::TooLarge { .. } => ErrorCode::DeviceRefused,
        SettingsError::Request(RequestError::Closed) => ErrorCode::NotConnected,
        SettingsError::Request(RequestError::NotNow) => ErrorCode::NotInSetup,
        SettingsError::Request(e) => {
            tracing::warn!("OSRP device: {e}");
            ErrorCode::DeviceRefused
        }
    })
}

/// Change settings of the OSRP device
///
/// Changes them together, as the device takes them: all or none. Each
/// value is checked against the settings read afresh first. Settings the
/// device protects with a key (`auth`) cannot be changed yet; secrets are
/// never sent over TCP. Only in setup.
///
/// Role: race control.
#[utoipa::path(
    put,
    path = "/api/controller/settings",
    tag = "controller",
    operation_id = "changeControllerSettings",
    extensions(("x-stability" = json!("experimental"))),
    request_body = SettingChanges,
    responses(
        (status = OK, description = "Changed", body = SettingsChanged),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or a \
            value the setting does not take (`invalid_setting_value`)"),
        (status = NOT_FOUND, description = "The device has no such setting (`unknown_setting`)"),
        (status = CONFLICT, description = "A run is under way or the start lights count down \
            (`not_in_setup`), no OSRP device is connected (`not_connected`), it has no \
            settings (`unsupported`), the setting needs the device's key \
            (`setting_protected`), or a secret over TCP (`insecure_link`)"),
        (status = BAD_GATEWAY, description = "The device refused or did not answer \
            (`device_refused`)"),
        NeedsLogin,
    )
)]
async fn change_settings(
    State(state): State<ControllerState>,
    headers: HeaderMap,
    body: Result<Json<SettingChanges>, JsonRejection>,
) -> ApiResult<Json<SettingsChanged>> {
    let Json(body) = body?;
    with_role(&state, &headers, Role::RaceControl, move |state| {
        let osrp = device_to_change(&state.app)?;
        let changes: Vec<(String, String)> = body.changes.into_iter().collect();
        let restart = osrp
            .change_settings(&changes, Some(in_setup(&state.app)))
            .map_err(settings_error)?;
        tracing::info!(
            "OSRP device {}: settings changed: {:?}",
            osrp.hello().uid,
            changes.iter().map(|(key, _)| key).collect::<Vec<_>>()
        );
        Ok(Json(SettingsChanged { restart }))
    })
    .await
}

/// Restart the OSRP device
///
/// The device enters the safe state and starts anew, e.g. so that changed
/// settings take effect; the service connects to it again. Only in setup.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/controller/restart",
    tag = "controller",
    operation_id = "restartController",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = NO_CONTENT, description = "The device restarts"),
        (status = CONFLICT, description = "A run is under way or the start lights count down \
            (`not_in_setup`), no OSRP device is connected (`not_connected`), or it cannot \
            restart on request (`unsupported`)"),
        (status = BAD_GATEWAY, description = "The device refused or did not answer \
            (`device_refused`)"),
        NeedsLogin,
    )
)]
async fn restart(
    State(state): State<ControllerState>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    with_role(&state, &headers, Role::Admin, |state| {
        let osrp = device_to_change(&state.app)?;
        osrp.restart(Some(in_setup(&state.app)))
            .map_err(settings_error)?;
        tracing::info!("OSRP device {}: restarted on request", osrp.hello().uid);
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;

    use axum::Router;
    use axum::body::Body;
    use axum::extract::Request;
    use axum::http::{Method, StatusCode, header};
    use serde_json::{Value, json};
    use slotpilot_cc_osrp::fake::{FakeDevice, FakeState};
    use slotpilot_cc_osrp::line::Line;
    use slotpilot_cc_wiring::{Input, LaneConfig, Level, WiringConfig};
    use slotpilot_store::Database;
    use tempfile::TempDir;
    use tower::ServiceExt;

    use super::*;
    use crate::api::SESSION_COOKIE;
    use crate::app::tests::app;
    use crate::connector::Device;
    use crate::openapi::assert_matches;

    struct Fixture {
        service: Router,
        app: App,
        admin: String,
        race_control: String,
        _folder: TempDir,
    }

    fn fixture() -> Fixture {
        let (app, _events, folder) = app();
        let auth = Auth::new(Database::open_in_memory().unwrap());
        let admin = auth.setup("Anna", "anna-password").unwrap().token;
        auth.create_user(Some(&admin), "Bert", "bert-password", Role::RaceControl)
            .unwrap();
        let race_control = auth
            .login("Bert", "bert-password", IpAddr::V4(Ipv4Addr::LOCALHOST))
            .unwrap()
            .token;
        Fixture {
            service: router(ControllerState {
                auth,
                app: app.clone(),
            })
            .split_for_parts()
            .0,
            app,
            admin,
            race_control,
            _folder: folder,
        }
    }

    impl Fixture {
        async fn send(
            &self,
            token: Option<&str>,
            method: Method,
            path: &str,
            body: Option<Value>,
        ) -> (StatusCode, Value) {
            let mut request = Request::builder()
                .method(method)
                .uri(path)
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
            let json = if bytes.is_empty() {
                Value::Null
            } else {
                serde_json::from_slice(&bytes).unwrap()
            };
            (status, json)
        }

        /// Connects a fake OSRP device with settings on a serial port.
        fn connect_device(&self) -> (slotpilot_cc_osrp::Osrp, Arc<Mutex<FakeState>>) {
            let (device, fake) = FakeDevice::new();
            {
                let mut fake = fake.lock().unwrap();
                fake.caps.push("settings".into());
                fake.settings = [
                    r#"SETTING radios set values=wifi,ble value=wifi,ble auth=1 restart=1 group="Radio" label="Radios""#,
                    r#"SETTING brightness int min=0 max=100 step=10 unit=% value=60 label="LED brightness""#,
                    r#"SETTING colour rgb value=FF0000 label="Colour""#,
                ]
                .iter()
                .map(|text| Line::parse(&format!("R1 {text}")).unwrap().fields)
                .collect();
            }
            let config = WiringConfig::new(vec![LaneConfig::new(
                Input {
                    number: 1,
                    active: Level::Low,
                },
                None,
            )]);
            let osrp =
                slotpilot_cc_osrp::start(device, config, slotpilot_cc_osrp::Timing::default())
                    .unwrap();
            osrp.controller.set_transport(Transport::Serial);
            self.app
                .link()
                .connect_osrp(Device::Osrp("COM3".into()), osrp.controller.clone());
            (osrp, fake)
        }
    }

    #[tokio::test]
    async fn race_control_sees_the_device_and_its_settings() {
        let f = fixture();
        let (status, _) = f.send(None, Method::GET, "/api/controller", None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, json) = f
            .send(Some(&f.race_control), Method::GET, "/api/controller", None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            json,
            json!({"kind": "simulator", "device": null, "may_change": true})
        );
        let (_osrp, _fake) = f.connect_device();
        let (status, json) = f
            .send(Some(&f.race_control), Method::GET, "/api/controller", None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["kind"], "osrp_serial");
        let device = &json["device"];
        assert_eq!(device["uid"], "F00D");
        assert_eq!(device["transport"], "serial");
        assert_eq!(device["port"], "COM3");
        // This service holds it.
        assert_eq!(device["held"], true);
        assert_eq!(
            device["capabilities"],
            json!([{"name": "io", "fields": []}, {"name": "settings", "fields": []}])
        );
        let settings = device["settings"].as_array().unwrap();
        assert_eq!(settings.len(), 3);
        assert_eq!(settings[0]["type"], "set");
        assert_eq!(settings[0]["auth"], true);
        assert_eq!(settings[0]["values"], json!(["wifi", "ble"]));
        assert_eq!(settings[1]["type"], "int");
        assert_eq!(settings[1]["step"], 10);
        assert_eq!(settings[1]["unit"], "%");
        assert_eq!(settings[2]["type"], "unknown");
        assert_eq!(settings[2]["type_name"], "rgb");
        let schema = |name: &str| json!({"$ref": format!("#/components/schemas/{name}")});
        assert_matches(schema("ControllerPage"), &json);
    }

    #[tokio::test]
    async fn race_control_changes_settings_the_device_does_not_protect() {
        let f = fixture();
        let (_osrp, fake) = f.connect_device();
        let token = Some(f.race_control.as_str());
        let path = "/api/controller/settings";
        let change = |key: &str, value: &str| Some(json!({"changes": {key: value}}));
        let (status, json) = f
            .send(token, Method::PUT, path, change("brightness", "80"))
            .await;
        assert_eq!((status, json), (StatusCode::OK, json!({"restart": false})));
        assert!(fake.lock().unwrap().settings[1].contains(&"value=80".to_owned()));
        for (key, value, status, code) in [
            ("radios", "ble", StatusCode::CONFLICT, "setting_protected"),
            (
                "brightness",
                "85",
                StatusCode::BAD_REQUEST,
                "invalid_setting_value",
            ),
            (
                "colour",
                "00FF00",
                StatusCode::BAD_REQUEST,
                "invalid_setting_value",
            ),
            ("volume", "3", StatusCode::NOT_FOUND, "unknown_setting"),
        ] {
            let (got, json) = f.send(token, Method::PUT, path, change(key, value)).await;
            assert_eq!((got, &json["error"]), (status, &json!(code)), "{key}");
        }
    }

    #[tokio::test]
    async fn nothing_changes_while_a_run_is_under_way() {
        let f = fixture();
        let staff = Some(Role::RaceControl);
        f.app
            .handle(r#"{"type":"select_kind","kind":"practice"}"#, staff)
            .unwrap();
        f.app.handle(r#"{"type":"start"}"#, staff).unwrap();
        let (_osrp, fake) = f.connect_device();
        let token = Some(f.race_control.as_str());
        let change = Some(json!({"changes": {"brightness": "90"}}));
        let (status, json) = f
            .send(token, Method::PUT, "/api/controller/settings", change)
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("not_in_setup"))
        );
        let (status, _) = f
            .send(
                Some(&f.admin),
                Method::POST,
                "/api/controller/restart",
                None,
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        let (_, page) = f.send(token, Method::GET, "/api/controller", None).await;
        assert_eq!(page["may_change"], false);
        assert_eq!(page["device"]["uid"], "F00D");
        // Nothing is asked of the device while the run is under way.
        let fake = fake.lock().unwrap();
        assert!(fake.received_starting("SETTINGS").is_empty());
        assert_eq!(fake.received_starting("INFO").len(), 1);
    }

    #[tokio::test]
    async fn only_administrators_restart_the_device_and_only_in_setup() {
        let f = fixture();
        let path = "/api/controller/restart";
        let (status, json) = f.send(Some(&f.admin), Method::POST, path, None).await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("not_connected"))
        );
        let (osrp, fake) = f.connect_device();
        let (status, _) = f
            .send(Some(&f.race_control), Method::POST, path, None)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let boot = fake.lock().unwrap().boot.clone();
        let (status, _) = f.send(Some(&f.admin), Method::POST, path, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while fake.lock().unwrap().boot == boot {
            assert!(std::time::Instant::now() < deadline, "no restart");
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(osrp);
    }
}
