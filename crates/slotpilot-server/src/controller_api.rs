//! The JSON HTTP API under `/api/controller` for the page that shows the
//! OSRP devices of the chosen track profile (each through the service's
//! connection to it, `device=profile:<device id>`), and the other OSRP
//! devices found (each through a session of its own, `device`): what it
//! is, its settings as it describes them, changing them and restarting the
//! device, its key (kept by uid in the database), firmware updates and its
//! bootloader. Administrators only. Nothing changes while a run is under
//! way or the start lights count down.
//! `ui/src/lib/api.ts` mirrors it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::body::Body;
use axum::body::Bytes;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use serde::{Deserialize, Serialize};
use slotpilot_cc_osrp::auth::Key;
use slotpilot_cc_osrp::settings::{Kind, Setting};
use slotpilot_cc_osrp::{OsrpController, RequestError, SettingsError, Transport, message};
use slotpilot_core::LockExt;
use slotpilot_store::{ControllerKind, Database, OsrpTarget, Role};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::App;
use crate::auth::{Auth, unix_now};
use crate::connector::{Device, Link, same_port};
use crate::devices::DeviceId;
use crate::diag_api::UsbDeviceDto;
use crate::firmware::{
    FirmwareUpdates, ImageInfo, MAX_IMAGE_BYTES, Source, UpdateJob, UpdateStatus, fits_board,
    inspect, link_source,
};
use crate::openapi::NeedsLogin;
use crate::osrp_devices::{DeviceTarget, FoundDevices, Reach};

/// How long `INFO` may take when the page asks.
const INFO_WAIT: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub struct ControllerState {
    pub auth: Auth,
    pub app: App,
    /// Where the devices' keys are kept.
    pub db: Arc<Mutex<Database>>,
    pub firmware: FirmwareUpdates,
    /// One firmware image taken in at a time.
    pub uploads: Arc<tokio::sync::Semaphore>,
    /// The devices found besides the track profile's, and the session to
    /// manage one of them.
    pub found_devices: FoundDevices,
}

impl ControllerState {
    /// The page's state; devices are found and reached through `reach`.
    pub fn new(
        auth: Auth,
        app: App,
        db: Arc<Mutex<Database>>,
        reach: Arc<dyn Reach>,
    ) -> ControllerState {
        let firmware = FirmwareUpdates::new(app.firmware_updating(), db.clone());
        let found_devices = FoundDevices::new(reach);
        found_devices.set_rules(
            {
                let app = app.clone();
                Arc::new(move || app.waits_in_setup())
            },
            {
                let firmware = firmware.clone();
                Arc::new(move || firmware.running())
            },
        );
        // An update whose image a device took before the service
        // restarted goes on.
        firmware.resume(|target| {
            if let Some(id) = target.and_then(profile_id) {
                return profile_source(&app, id);
            }
            match target.and_then(DeviceTarget::parse) {
                Some(target) => found_source(&found_devices, target),
                None => link_source(app.link().clone()),
            }
        });
        ControllerState {
            firmware,
            auth,
            app,
            db,
            uploads: Arc::new(tokio::sync::Semaphore::new(1)),
            found_devices,
        }
    }
}

/// Where the track profile's device `id` is reached again: through its link,
/// as the chosen track profile has it then.
fn profile_source(app: &App, id: DeviceId) -> Source {
    let app = app.clone();
    Arc::new(move || app.links().get(&id).and_then(|link| link.osrp()))
}

/// How a request names a device of the chosen track profile (`device`):
/// `profile:` and the device's id in the track profile.
const PROFILE_LINK: &str = "profile:";

/// The link that names the track profile's device `id` in requests.
fn profile_link(id: &DeviceId) -> String {
    format!("{PROFILE_LINK}{id}")
}

/// The device id `link` names as a device of the track profile, if it is
/// such a link.
fn profile_id(link: &str) -> Option<DeviceId> {
    link.strip_prefix(PROFILE_LINK).and_then(DeviceId::new)
}

/// Where a device found is reached again: its session, or a new one.
fn found_source(found_devices: &FoundDevices, target: DeviceTarget) -> Source {
    let found_devices = found_devices.clone();
    Arc::new(move || {
        found_devices
            .open(&target)
            .ok()
            .map(|managed| managed.controller)
    })
}

/// Which device a request is about.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct Chosen {
    /// A device by its `link` from `GET /api/controller/devices`: one of
    /// the chosen track profile (`profile:<device id>`) or one found
    /// (`serial:<port>`, `tcp:<uid>`, `ble:<uid>`); or a device named by
    /// how it is reached (`serial:<port>`, `tcp:<host>:<port>`). The track
    /// profile's main device if left out; a device of the track profile
    /// however the link names it.
    device: Option<String>,
}

/// Which device the page is about, and how much to ask it.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct PageQuery {
    /// A device by its `link` from `GET /api/controller/devices`: one of
    /// the chosen track profile (`profile:<device id>`) or one found
    /// (`serial:<port>`, `tcp:<uid>`, `ble:<uid>`); or a device named by
    /// how it is reached (`serial:<port>`, `tcp:<host>:<port>`). The track
    /// profile's main device if left out; a device of the track profile
    /// however the link names it.
    device: Option<String>,
    /// For a device of the track profile: only what is known without asking
    /// the device anything (no `INFO`, `SETTINGS` or `AUTH`), e.g. for a
    /// list of devices. A device found is opened either way.
    #[serde(default)]
    brief: bool,
}

/// The device a request is about.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Choice {
    /// A device of the chosen track profile, by its id, through the
    /// service's connection to it.
    Profile(DeviceId),
    /// A device found, through a session of its own.
    Found(DeviceTarget),
}

/// The device `device` names; the track profile's main device for none,
/// and a device of the track profile for a link that names one, so that
/// none of the race's devices is ever greeted by a second session.
fn choose(app: &App, device: Option<&str>) -> Result<Choice, ApiError> {
    let Some(link) = device else {
        return Ok(Choice::Profile(main_id(app)));
    };
    if link.starts_with(PROFILE_LINK) {
        return profile_id(link)
            .filter(|id| app.links().get(id).is_some())
            .map(Choice::Profile)
            .ok_or(ApiError::Code(ErrorCode::BadRequest));
    }
    let target = DeviceTarget::parse(link).ok_or(ApiError::Code(ErrorCode::BadRequest))?;
    Ok(match profile_device(app, &target) {
        Some((id, _)) => Choice::Profile(id),
        None => Choice::Found(target),
    })
}

/// The id of the track profile's main device.
fn main_id(app: &App) -> DeviceId {
    let links = app.links().all();
    links
        .iter()
        .find(|(_, link)| link.is_main())
        .or(links.first())
        .map(|(id, _)| *id)
        .unwrap_or_else(crate::devices::stand_in)
}

/// The link to the track profile's device `id`; gone if another track
/// profile was chosen since.
fn link_of(app: &App, id: &DeviceId) -> Result<Link, ApiError> {
    app.links()
        .get(id)
        .ok_or(ApiError::Code(ErrorCode::NotConnected))
}

/// The device of the chosen track profile that `target` is, with its link.
fn profile_device(app: &App, target: &DeviceTarget) -> Option<(DeviceId, Link)> {
    app.links()
        .all()
        .into_iter()
        .find(|(_, link)| is_linked_device(link, target, app))
}

/// The device of the chosen track profile whose uid is `uid`, with its
/// link.
fn profile_uid(app: &App, uid: &str) -> Option<(DeviceId, Link)> {
    app.links()
        .all()
        .into_iter()
        .find(|(_, link)| has_uid(link, uid, app))
}

/// Whether `target` is the device `link` connects: its port, or its uid
/// as the track profile names it or as the device connected says.
fn is_linked_device(link: &Link, target: &DeviceTarget, app: &App) -> bool {
    match target {
        DeviceTarget::Serial(port) => link
            .wanted_device()
            .as_ref()
            .and_then(Device::port)
            .is_some_and(|wanted| same_port(wanted, port)),
        DeviceTarget::Tcp(OsrpTarget::Uid(uid)) | DeviceTarget::Ble(uid) => has_uid(link, uid, app),
        DeviceTarget::Tcp(address @ OsrpTarget::Address { .. }) => link
            .wanted_device()
            .as_ref()
            .and_then(Device::address)
            .is_some_and(|wanted| wanted.eq_ignore_ascii_case(&address.to_string())),
    }
}

/// Whether `uid` is the uid of the device `link` connects: as the track
/// profile names it, as the device connected says, or as the session kept
/// with it says.
fn has_uid(link: &Link, uid: &str, app: &App) -> bool {
    let named = link
        .wanted_device()
        .as_ref()
        .and_then(Device::uid)
        .is_some_and(|wanted| wanted.eq_ignore_ascii_case(uid));
    let connected = link
        .osrp()
        .is_some_and(|osrp| osrp.hello().uid.eq_ignore_ascii_case(uid));
    let kept = link
        .wanted_device()
        .and_then(|device| device.link())
        .and_then(|link| crate::connector::Target::kept_session(app, &link))
        .is_some_and(|kept| kept.uid.eq_ignore_ascii_case(uid));
    named || connected || kept
}

/// What opening a session with the device found `target` came to.
fn open_error(target: &DeviceTarget, error: slotpilot_cc_osrp::OpenError) -> ApiError {
    match error {
        slotpilot_cc_osrp::OpenError::Held => ApiError::Code(ErrorCode::DeviceHeld),
        error if no_osrp_device(target, &error) => ApiError::Code(ErrorCode::NoOsrpDevice),
        error => {
            tracing::warn!("cannot open a session with the OSRP device: {error}");
            ApiError::Code(ErrorCode::NotConnected)
        }
    }
}

/// Whether `error` says that nothing speaking OSRP is on the serial port
/// `target` names: a port lists no device before it is opened.
fn no_osrp_device(target: &DeviceTarget, error: &slotpilot_cc_osrp::OpenError) -> bool {
    use slotpilot_cc_osrp::OpenError;
    matches!(target, DeviceTarget::Serial(_))
        && matches!(error, OpenError::NoAnswer | OpenError::Malformed(_))
}

/// The kind of controller a device found is, by how it is reached.
fn found_kind(target: &DeviceTarget) -> ControllerKind {
    match target {
        DeviceTarget::Serial(_) => ControllerKind::OsrpSerial,
        DeviceTarget::Tcp(_) => ControllerKind::OsrpTcp,
        DeviceTarget::Ble(_) => ControllerKind::OsrpBle,
    }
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
        .routes(routes!(found_devices))
        .routes(routes!(change_settings))
        .routes(routes!(restart))
        .routes(routes!(set_name))
        .routes(routes!(set_key, export_key, clear_key))
        .routes(routes!(store_key, forget_key))
        .routes(routes!(check_firmware))
        .routes(routes!(update_firmware, firmware_status))
        .routes(routes!(bootloader))
}

/// Runs `work` where it may block, after checking the login's role.
async fn with_role<T: Send + 'static>(
    state: &ControllerState,
    headers: &HeaderMap,
    role: Role,
    work: impl FnOnce(&ControllerState, Role) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let state = state.clone();
    let token = credential(headers);
    let result = tokio::task::spawn_blocking(move || {
        let caller = state.auth.require_role(token.as_deref(), role)?;
        work(&state, caller.role())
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
    /// The OSRP device the track profile names has a session of another
    /// host (`ERR held`; `INFO` says `held=1`), so the service cannot
    /// connect to it and tries again every few seconds: another computer
    /// holds it, or a session of this service's that it lost (e.g. in a
    /// crash), which the device ends 60 s after its last line.
    pub held_elsewhere: bool,
    /// The device found that is shown (its `link`), `null` for a device
    /// of the chosen track profile.
    #[schema(required = true)]
    pub chosen: Option<String>,
    /// The id of the track profile's device shown, `null` for a device
    /// found.
    #[schema(required = true, value_type = Option<String>)]
    pub profile_device: Option<DeviceId>,
    /// The name the track profile gives the device shown, `null` for a
    /// device found.
    #[schema(required = true)]
    pub profile_name: Option<String>,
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
    pub transport: Option<Transport>,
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
    /// Whether the firmware it runs was applied by an update and is on
    /// trial, not kept yet: a restart now brings back the firmware before.
    pub trial: bool,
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
    /// Whether the service keeps a key of the device, to prove protected
    /// actions with.
    pub key_stored: bool,
    /// Whether the device has a key, as it says when asked (`AUTH`); `null`
    /// if it offers no proofs, or while nothing is asked of it (a run, the
    /// start lights). It does not say whether the key kept is the same.
    #[schema(required = true)]
    pub key_on_device: Option<bool>,
    /// The largest firmware image it takes; `null` if it cannot be updated
    /// over the connection (capability `update`).
    #[schema(required = true)]
    pub update_max: Option<u64>,
    /// Whether it can restart into its maker's bootloader.
    pub bootloader: bool,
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
fn device_of(
    osrp: &OsrpController,
    quiet: bool,
    key_stored: bool,
    port: Option<String>,
    address: Option<String>,
) -> OsrpDeviceDto {
    let hello = osrp.hello();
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
        transport: osrp.transport(),
        port,
        address,
        conn: info.as_ref().map_or(hello.conn, |info| info.conn),
        held: info.as_ref().is_none_or(|info| info.held),
        safe: info.as_ref().map_or(osrp.safe(), |info| info.safe),
        trial: info.as_ref().map_or(hello.trial, |info| info.trial),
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
        key_stored,
        key_on_device: if quiet {
            None
        } else {
            osrp.has_key(None).ok().flatten()
        },
        update_max: osrp
            .has("update")
            .then(|| osrp.update_max().map(|max| max as u64))
            .flatten(),
        bootloader: osrp.has("bootloader"),
    }
}

/// The controller and its OSRP device
///
/// The kind of controller of a device of the chosen track profile (the
/// main one, or the one `device` names as `profile:<device id>`) and,
/// while an OSRP device is connected for it, what the device says about
/// itself (asked afresh with `INFO`, unless `brief`), its capabilities and
/// its settings (read afresh, unless `brief`). Reading disturbs no race.
/// With `device` naming a device found, that device, opened through a
/// session of its own: this is where a device listed is first connected
/// to.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/controller",
    tag = "controller",
    operation_id = "getController",
    extensions(("x-stability" = json!("experimental"))),
    params(PageQuery),
    responses(
        (status = BAD_REQUEST, description = "Not a device's link (`bad_request`)"),
        (status = OK, description = "The controller", body = ControllerPageDto),
        (status = CONFLICT, description = "A device found (`device`) needs a session of its \
            own: not while a run is under way (`not_in_setup`), not while another computer \
            holds it (`device_held`), not while it cannot be reached (`not_connected`), never \
            the track profile's device (`profile_device`); on a serial port, no OSRP device \
            answers (`no_osrp_device`)"),
        NeedsLogin,
    )
)]
async fn get_controller(
    State(state): State<ControllerState>,
    Query(chosen): Query<PageQuery>,
    headers: HeaderMap,
) -> ApiResult<Json<ControllerPageDto>> {
    with_role(&state, &headers, Role::Admin, move |state, _| {
        let app = &state.app;
        match choose(app, chosen.device.as_deref())? {
            Choice::Profile(id) => {
                let link = link_of(app, &id)?;
                let status = link.status();
                Ok(Json(ControllerPageDto {
                    kind: status.kind,
                    device: link
                        .osrp()
                        .map(|osrp| {
                            let key_stored = stored_key(state, &osrp.hello().uid)?.is_some();
                            Ok::<_, ApiError>(device_of(
                                &osrp,
                                chosen.brief || !app.waits_in_setup(),
                                key_stored,
                                status.port.clone(),
                                status.address.clone(),
                            ))
                        })
                        .transpose()?,
                    may_change: app.waits_in_setup(),
                    held_elsewhere: link.held_elsewhere(),
                    chosen: None,
                    profile_device: Some(id),
                    profile_name: app.device_name(&id),
                }))
            }
            Choice::Found(target) => {
                let managed = found_to_change(state, &target)?;
                let osrp = &managed.controller;
                let key_stored = stored_key(state, &osrp.hello().uid)?.is_some();
                let port = match &target {
                    DeviceTarget::Serial(port) => Some(port.clone()),
                    _ => None,
                };
                Ok(Json(ControllerPageDto {
                    kind: found_kind(&target),
                    device: Some(device_of(osrp, false, key_stored, port, managed.address)),
                    may_change: app.waits_in_setup(),
                    held_elsewhere: false,
                    chosen: Some(target.link()),
                    profile_device: None,
                    profile_name: None,
                }))
            }
        }
    })
    .await
}

/// An OSRP device of the chosen track profile, or one found besides or as
/// one of those, as it is known without connecting to it: a USB serial
/// port (not known to be an OSRP device until opened), a device announced
/// on the network (its mDNS TXT record) or one in the last search over
/// Bluetooth LE (its scan response). The track profile's devices and the
/// one this page manages are described from their sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = FoundDevice)]
pub struct FoundDeviceDto {
    /// How it is named in the other requests (`device`): a device of the
    /// track profile as `profile:<device id>`, one found by how it is
    /// reached, `serial:<port>`, `tcp:<uid>`, `tcp:<host>:<port>` or
    /// `ble:<uid>`.
    pub link: String,
    pub transport: Transport,
    /// The serial port, for a device on one.
    #[schema(required = true)]
    pub port: Option<String>,
    /// What the USB descriptors of the serial port say, for one; they name
    /// the chip the port is on, never which OSRP device answers there.
    #[schema(required = true)]
    pub usb: Option<UsbDeviceDto>,
    /// The network address, for a device on the network.
    #[schema(required = true)]
    pub address: Option<String>,
    /// What the device gives away without a connection (mDNS, the scan
    /// response), or what its session says; `null` where not known. On a
    /// serial port nothing is known until the device is opened.
    #[schema(required = true)]
    pub uid: Option<String>,
    #[schema(required = true)]
    pub name: Option<String>,
    #[schema(required = true)]
    pub board: Option<String>,
    #[schema(required = true)]
    pub firmware: Option<String>,
    /// The OSRP version it speaks, `major.minor`.
    #[schema(required = true)]
    pub proto: Option<String>,
    /// Whether a host holds it now; known only for the track profile's
    /// devices and the one this page manages, `null` (unknown until opened)
    /// for every other.
    #[schema(required = true)]
    pub held: Option<bool>,
    /// Whether it is in the safe state; known as `held` is.
    #[schema(required = true)]
    pub safe: Option<bool>,
    /// It is a device the chosen track profile uses: managed as that,
    /// never through a session of its own.
    pub profile: bool,
    /// This page manages it now, through a session of its own.
    pub managed: bool,
    /// The id of the track profile's device it is, for one.
    #[schema(required = true, value_type = Option<String>)]
    pub profile_device: Option<DeviceId>,
    /// The name the track profile gives it, for one of its devices.
    #[schema(required = true)]
    pub profile_name: Option<String>,
}

impl FoundDeviceDto {
    fn new(target: &DeviceTarget) -> FoundDeviceDto {
        FoundDeviceDto {
            link: target.link(),
            transport: target.transport(),
            port: match target {
                DeviceTarget::Serial(port) => Some(port.clone()),
                _ => None,
            },
            usb: None,
            address: None,
            uid: target.uid().map(str::to_owned),
            name: None,
            board: None,
            firmware: None,
            proto: None,
            held: None,
            safe: None,
            profile: false,
            managed: false,
            profile_device: None,
            profile_name: None,
        }
    }

    /// The track profile's device `id`, as it is known through its link.
    fn of_profile(app: &App, id: DeviceId, link: &Link, transport: Transport) -> FoundDeviceDto {
        let status = link.status();
        let osrp = link.osrp();
        let found = FoundDeviceDto {
            link: profile_link(&id),
            transport,
            port: status.port,
            usb: None,
            address: status.address,
            uid: status.uid,
            name: None,
            board: None,
            firmware: None,
            proto: None,
            held: (osrp.is_some() || link.held_elsewhere()).then_some(true),
            safe: osrp.as_ref().map(|osrp| osrp.safe()),
            profile: true,
            managed: false,
            profile_device: Some(id),
            profile_name: app.device_name(&id),
        };
        match &osrp {
            Some(osrp) => found.with_hello(&osrp.hello()),
            None => found,
        }
    }

    fn with_hello(mut self, hello: &slotpilot_cc_osrp::Hello) -> FoundDeviceDto {
        self.uid = Some(hello.uid.clone());
        self.name = Some(hello.name.clone()).filter(|name| !name.is_empty());
        self.board = Some(hello.board.clone());
        self.firmware = Some(hello.firmware.clone());
        self.proto = Some(format!("{}.{}", hello.proto.0, hello.proto.1));
        self
    }
}

/// How an OSRP device of `kind` is reached; `None` for another kind.
fn osrp_transport(kind: ControllerKind) -> Option<Transport> {
    match kind {
        ControllerKind::OsrpSerial => Some(Transport::Serial),
        ControllerKind::OsrpTcp => Some(Transport::Tcp),
        ControllerKind::OsrpBle => Some(Transport::Ble),
        _ => None,
    }
}

/// The OSRP devices of the chosen track profile, each described through
/// its own link, then the devices found: the USB serial ports, the
/// devices announced on the network and those in the last search over
/// Bluetooth LE that have a uid, none connected to. A device found that is
/// one of the track profile's, and the one this page manages, are
/// described from their sessions.
fn find_devices(state: &ControllerState) -> Vec<FoundDeviceDto> {
    let app = &state.app;
    let reach = state.found_devices.reach();
    let managed = state.found_devices.current();
    let mut devices: Vec<FoundDeviceDto> = app
        .links()
        .all()
        .into_iter()
        .filter_map(|(id, link)| {
            let transport = osrp_transport(link.status().kind)?;
            Some(FoundDeviceDto::of_profile(app, id, &link, transport))
        })
        .collect();
    let known = |mut found: FoundDeviceDto, target: &DeviceTarget| {
        if let Some((id, link)) = profile_device(app, target) {
            found.profile = true;
            found.profile_device = Some(id);
            found.profile_name = app.device_name(&id);
            if let Some(osrp) = link.osrp() {
                found = found.with_hello(&osrp.hello());
                found.held = Some(true);
                found.safe = Some(osrp.safe());
            }
        } else if let Some(managed) = managed.as_ref().filter(|managed| managed.target == *target) {
            found = found.with_hello(&managed.controller.hello());
            found.managed = true;
            found.held = Some(true);
            found.safe = Some(managed.controller.safe());
            found.address = found.address.or(managed.address.clone());
        }
        found
    };
    for port in reach.ports() {
        let target = DeviceTarget::Serial(port.name);
        let mut found = FoundDeviceDto::new(&target);
        found.usb = port.device.as_ref().map(UsbDeviceDto::of);
        devices.push(known(found, &target));
    }
    for announced in reach.announced() {
        let target = DeviceTarget::Tcp(OsrpTarget::Uid(announced.uid));
        let mut found = FoundDeviceDto::new(&target);
        found.address = announced.address;
        found.name = announced.name;
        found.board = announced.board;
        found.firmware = announced.firmware;
        found.proto = announced.proto;
        devices.push(known(found, &target));
    }
    for nearby in reach.nearby() {
        // One without a uid cannot be told apart, so it cannot be opened;
        // the search lists it (`GET /api/diagnostics/ble`).
        let Some(uid) = nearby.uid else {
            continue;
        };
        let target = DeviceTarget::Ble(uid);
        let mut found = FoundDeviceDto::new(&target);
        found.name = nearby.name;
        found.board = nearby.board;
        found.firmware = nearby.firmware;
        devices.push(known(found, &target));
    }
    devices
}

/// OSRP devices found
///
/// First every OSRP device of the chosen track profile (`profile:<device
/// id>`, in the profile's order, connected or not), then the OSRP devices
/// found without connecting to any: the USB serial ports with their USB
/// descriptors (whether an OSRP device answers on one is known only once
/// it is opened), the devices announced on the network (mDNS) and those in
/// the last search over Bluetooth LE (`POST /api/diagnostics/ble` starts
/// one) that advertise a uid or were reached before. The devices the
/// chosen track profile uses and the one this page manages are described
/// from their sessions (a device found that is one of the track profile's
/// is marked `profile`, never managed on its own); `held` and `safe` are
/// unknown (`null`) for every other. Each one's `link` names it in the
/// other requests of the controller page (`device`), e.g. to set up a
/// spare device; a device is connected to only once it is opened.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/controller/devices",
    tag = "controller",
    operation_id = "listFoundControllers",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The devices found", body = Vec<FoundDeviceDto>),
        NeedsLogin,
    )
)]
async fn found_devices(
    State(state): State<ControllerState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<FoundDeviceDto>>> {
    with_role(&state, &headers, Role::Admin, |state, _| {
        Ok(Json(find_devices(state)))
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

/// The device a request is about, while nothing runs: no run, no
/// countdown, no firmware update. A device found gets a session of its
/// own.
fn device_to_change(
    state: &ControllerState,
    choice: &Choice,
) -> Result<Arc<OsrpController>, ApiError> {
    match choice {
        Choice::Profile(id) => {
            let app = &state.app;
            if !app.waits_in_setup() {
                return Err(ApiError::Code(ErrorCode::NotInSetup));
            }
            if state.firmware.running() {
                return Err(ApiError::Code(ErrorCode::UpdateRunning));
            }
            link_of(app, id)?
                .osrp()
                .ok_or(ApiError::Code(ErrorCode::NotConnected))
        }
        Choice::Found(target) => Ok(found_to_change(state, target)?.controller),
    }
}

/// The session with the device found `target`, while nothing runs.
fn found_to_change(
    state: &ControllerState,
    target: &DeviceTarget,
) -> Result<crate::osrp_devices::Managed, ApiError> {
    if !state.app.waits_in_setup() {
        return Err(ApiError::Code(ErrorCode::NotInSetup));
    }
    if state.firmware.running() {
        return Err(ApiError::Code(ErrorCode::UpdateRunning));
    }
    // Never a session of its own with the race's device, however it is
    // reached: asked INFO first, before any session is opened. A serial
    // port is first known to have an OSRP device here.
    let open = state
        .found_devices
        .current()
        .is_some_and(|managed| managed.target == *target);
    if !open {
        match state.found_devices.reach().info(target) {
            Ok(info) if profile_uid(&state.app, &info.uid).is_some() => {
                return Err(ApiError::Code(ErrorCode::ProfileDevice));
            }
            Err(error) if no_osrp_device(target, &error) => {
                return Err(ApiError::Code(ErrorCode::NoOsrpDevice));
            }
            _ => {}
        }
    }
    state
        .found_devices
        .open(target)
        .map_err(|error| open_error(target, error))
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
        SettingsError::NoKey => ErrorCode::NoDeviceKey,
        SettingsError::NotSerial => ErrorCode::InsecureLink,
        SettingsError::Missing(_) => ErrorCode::Unsupported,
        SettingsError::DeviceHasKey => ErrorCode::DeviceHasKey,
        SettingsError::DeviceHasNoKey => ErrorCode::DeviceHasNoKey,
        SettingsError::ApplyUnanswered => ErrorCode::DeviceRefused,
        SettingsError::TooLarge { .. } => ErrorCode::ImageTooLarge,
        SettingsError::InvalidName => ErrorCode::InvalidDeviceName,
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
/// device protects with its key (`auth`) are proved with the key kept for
/// the device (`setting_protected` without one); secrets are never sent
/// over TCP. Only in setup.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/controller/settings",
    tag = "controller",
    operation_id = "changeControllerSettings",
    extensions(("x-stability" = json!("experimental"))),
    params(Chosen),
    request_body = SettingChanges,
    responses(
        (status = OK, description = "Changed", body = SettingsChanged),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or a \
            value the setting does not take (`invalid_setting_value`)"),
        (status = NOT_FOUND, description = "The device has no such setting (`unknown_setting`)"),
        (status = CONFLICT, description = "A run is under way or the start lights count down \
            (`not_in_setup`), a firmware update runs (`update_running`), no OSRP device is connected (`not_connected`), it has no \
            settings (`unsupported`), the setting needs the device's key and none is kept \
            (`setting_protected`), the device has another key (`device_has_key`) or none (`device_has_no_key`), or a secret \
            over TCP (`insecure_link`). \
            For a device found (`device`): another computer holds it (`device_held`), or it is \
            the track profile's device (`profile_device`)"),
        (status = BAD_GATEWAY, description = "The device refused or did not answer \
            (`device_refused`)"),
        NeedsLogin,
    )
)]
async fn change_settings(
    State(state): State<ControllerState>,
    Query(chosen): Query<Chosen>,
    headers: HeaderMap,
    body: Result<Json<SettingChanges>, JsonRejection>,
) -> ApiResult<Json<SettingsChanged>> {
    let Json(body) = body?;
    with_role(&state, &headers, Role::Admin, move |state, _| {
        let osrp = device_to_change(state, &choose(&state.app, chosen.device.as_deref())?)?;
        let changes: Vec<(String, String)> = body.changes.into_iter().collect();
        let guard = Some(in_setup(&state.app));
        let restart = with_keys(state, &osrp.hello().uid, |key| {
            osrp.change_settings_with(&changes, guard.clone(), key)
        })?;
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
    params(Chosen),
    responses(
        (status = BAD_REQUEST, description = "Not a device's link (`bad_request`)"),
        (status = NO_CONTENT, description = "The device restarts"),
        (status = CONFLICT, description = "A run is under way or the start lights count down \
            (`not_in_setup`), a firmware update runs (`update_running`), no OSRP device is connected (`not_connected`), or it cannot \
            restart on request (`unsupported`). \
            For a device found (`device`): another computer holds it (`device_held`), or it is \
            the track profile's device (`profile_device`)"),
        (status = BAD_GATEWAY, description = "The device refused or did not answer \
            (`device_refused`)"),
        NeedsLogin,
    )
)]
async fn restart(
    State(state): State<ControllerState>,
    Query(chosen): Query<Chosen>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    with_role(&state, &headers, Role::Admin, move |state, _| {
        let osrp = device_to_change(state, &choose(&state.app, chosen.device.as_deref())?)?;
        osrp.restart(Some(in_setup(&state.app)))
            .map_err(settings_error)?;
        tracing::info!("OSRP device {}: restarted on request", osrp.hello().uid);
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// The name to give the OSRP device.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = ControllerName)]
struct NameBody {
    /// At most 32 bytes of UTF-8, without `"`, `\` and control characters;
    /// empty for none.
    name: String,
}

/// Name the OSRP device
///
/// The device stores the name (`NAME`, capability `persist`) and advertises
/// itself with it on the network and over Bluetooth LE from then on. Hosts
/// know a device by its uid, never by its name, so track profiles stay as
/// they are. Leading and trailing spaces are dropped. Only in setup.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/controller/name",
    tag = "controller",
    operation_id = "nameController",
    extensions(("x-stability" = json!("experimental"))),
    params(Chosen),
    request_body = NameBody,
    responses(
        (status = NO_CONTENT, description = "Named"),
        (status = BAD_REQUEST, description = "Not the expected JSON or not a device's link \
            (`bad_request`), or a name the device would not take (`invalid_device_name`)"),
        (status = CONFLICT, description = "A run is under way or the start lights count down \
            (`not_in_setup`), a firmware update runs (`update_running`), no OSRP device is \
            connected (`not_connected`), or it stores no name (`unsupported`). \
            For a device found (`device`): another computer holds it (`device_held`), or it is \
            the track profile's device (`profile_device`)"),
        (status = BAD_GATEWAY, description = "The device refused or did not answer \
            (`device_refused`)"),
        NeedsLogin,
    )
)]
async fn set_name(
    State(state): State<ControllerState>,
    Query(chosen): Query<Chosen>,
    headers: HeaderMap,
    body: Result<Json<NameBody>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let Json(body) = body?;
    with_role(&state, &headers, Role::Admin, move |state, _| {
        let osrp = device_to_change(state, &choose(&state.app, chosen.device.as_deref())?)?;
        let name = body.name.trim();
        osrp.set_name(name, Some(in_setup(&state.app)))
            .map_err(settings_error)?;
        tracing::info!("OSRP device {}: named {name:?}", osrp.hello().uid);
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// The key kept for the device `uid`, if any.
fn stored_key(state: &ControllerState, uid: &str) -> Result<Option<Key>, ApiError> {
    let db = state.db.lock_or_recover();
    let kept = db.device_key(uid).map_err(|error| {
        tracing::error!("{error}");
        ApiError::Code(ErrorCode::Internal)
    })?;
    Ok(kept.and_then(|hex| Key::from_hex(&hex)))
}

/// The keys the device `uid` may have: the kept one, then one on its way
/// whose `KEY set` went unanswered.
fn keys_of(state: &ControllerState, uid: &str) -> Result<Vec<Key>, ApiError> {
    let db = state.db.lock_or_recover();
    let internal = |error: slotpilot_store::DbError| {
        tracing::error!("{error}");
        ApiError::Code(ErrorCode::Internal)
    };
    let kept = db.device_key(uid).map_err(internal)?;
    let pending = db.pending_device_keys(uid).map_err(internal)?;
    Ok(kept
        .into_iter()
        .chain(pending)
        .filter_map(|hex| Key::from_hex(&hex))
        .collect())
}

/// A key on its way that a command proved with it and answered `OK`
/// showed to be the device's becomes the kept one.
fn key_found(db: &Mutex<Database>, uid: &str, key: &Key) {
    let db = db.lock_or_recover();
    let pending = db.pending_device_keys(uid).unwrap_or_default();
    if pending
        .iter()
        .any(|pending| Key::from_hex(pending).as_ref() == Some(key))
    {
        if let Err(error) = db.confirm_device_key(uid, &key.to_hex(), unix_now()) {
            tracing::error!("{error}");
        } else {
            tracing::info!("OSRP device {uid}: the key on its way is the one it has");
        }
    }
}

/// Runs `action` with each key the device may have until one is the
/// device's (any answer but `DeviceHasKey`); without a key kept, with
/// none (an action needing one then says so).
fn with_keys<T>(
    state: &ControllerState,
    uid: &str,
    action: impl Fn(Option<&Key>) -> Result<T, SettingsError>,
) -> Result<T, ApiError> {
    let keys = keys_of(state, uid)?;
    if keys.is_empty() {
        return action(None).map_err(settings_error);
    }
    let mut result = Err(SettingsError::DeviceHasKey);
    for key in &keys {
        result = action(Some(key));
        if !matches!(result, Err(SettingsError::DeviceHasKey)) {
            // Only an answer `OK` to the proved command shows the key.
            if result.is_ok() {
                key_found(&state.db, uid, key);
            }
            break;
        }
    }
    result.map_err(settings_error)
}

fn keep_key(state: &ControllerState, uid: &str, key: &Key) -> Result<(), ApiError> {
    let now = unix_now();
    let db = state.db.lock_or_recover();
    db.set_device_key(uid, &key.to_hex(), now).map_err(|error| {
        tracing::error!("{error}");
        ApiError::Code(ErrorCode::Internal)
    })
}

/// The device a request is about, for what changes nothing on it: the
/// track profile's whatever runs; a device found only while nothing runs,
/// since it needs a session of its own.
fn device_for(state: &ControllerState, choice: &Choice) -> Result<Arc<OsrpController>, ApiError> {
    match choice {
        Choice::Profile(id) => link_of(&state.app, id)?
            .osrp()
            .ok_or(ApiError::Code(ErrorCode::NotConnected)),
        Choice::Found(_) => device_to_change(state, choice),
    }
}

/// A key to set: given as 64 hex digits, or a new random one if left out.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = DeviceKeyChoice)]
struct KeyChoice {
    #[serde(default)]
    key: Option<String>,
}

/// A device's key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = DeviceKey)]
pub struct KeyDto {
    /// 64 hex digits.
    pub key: String,
}

fn key_of(text: &str) -> Result<Key, ApiError> {
    Key::from_hex(text).ok_or(ApiError::Code(ErrorCode::InvalidKey))
}

/// Set the OSRP device's key
///
/// Sets a new key on the device with `KEY set` (a random one, or the one
/// given) and keeps it for the device's uid; while the device has a key,
/// the kept one proves the change. Only over a serial link (USB), only in
/// setup. A device whose key is not kept must have it cleared at the device
/// first (`device_has_key`).
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/controller/key",
    tag = "controller",
    operation_id = "setControllerKey",
    extensions(("x-stability" = json!("experimental"))),
    params(Chosen),
    request_body = KeyChoice,
    responses(
        (status = NO_CONTENT, description = "Set and kept"),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or no key \
            of 64 hex digits (`invalid_key`)"),
        (status = CONFLICT, description = "A run is under way or the start lights count down \
            (`not_in_setup`), a firmware update runs (`update_running`), no OSRP device is connected (`not_connected`), not over a serial \
            link (`insecure_link`), or the device has a key that is not kept \
            (`device_has_key`). \
            For a device found (`device`): another computer holds it (`device_held`), or it is \
            the track profile's device (`profile_device`)"),
        (status = BAD_GATEWAY, description = "The device refused or did not answer \
            (`device_refused`)"),
        NeedsLogin,
    )
)]
async fn set_key(
    State(state): State<ControllerState>,
    Query(chosen): Query<Chosen>,
    headers: HeaderMap,
    body: Result<Json<KeyChoice>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let Json(body) = body?;
    with_role(&state, &headers, Role::Admin, move |state, _| {
        let new = match body.key.as_deref() {
            Some(text) => key_of(text)?,
            None => Key::random(),
        };
        let osrp = device_to_change(state, &choose(&state.app, chosen.device.as_deref())?)?;
        let uid = osrp.hello().uid;
        let candidates = keys_of(state, &uid)?;
        // Kept as on its way first, beside any older one still unresolved:
        // if the answer is lost, the device may have any of them, and the
        // next proof finds out which.
        {
            let db = state.db.lock_or_recover();
            db.add_pending_device_key(&uid, &new.to_hex(), unix_now())
                .map_err(|error| {
                    tracing::error!("{error}");
                    ApiError::Code(ErrorCode::Internal)
                })?;
        }
        let mut result = if candidates.is_empty() {
            osrp.set_key(&new, None)
        } else {
            Err(SettingsError::DeviceHasKey)
        };
        for current in &candidates {
            result = osrp.set_key(&new, Some(current));
            if !matches!(result, Err(SettingsError::DeviceHasKey)) {
                break;
            }
        }
        let db = state.db.lock_or_recover();
        let stored = match &result {
            Ok(()) => db.confirm_device_key(&uid, &new.to_hex(), unix_now()),
            // Unknown whether it took it: both stay known.
            Err(SettingsError::Request(RequestError::NoAnswer | RequestError::Closed)) => {
                tracing::warn!(
                    "OSRP device {uid}: no answer to KEY set; the new key is kept as pending"
                );
                Ok(())
            }
            Err(_) => db.forget_pending_device_key(&uid, &new.to_hex()),
        };
        stored.map_err(|error| {
            tracing::error!("{error}");
            ApiError::Code(ErrorCode::Internal)
        })?;
        result.map_err(settings_error)?;
        tracing::info!("OSRP device {uid}: key set and kept");
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Show the OSRP device's key
///
/// The key kept for the connected device, e.g. to keep it elsewhere or to
/// give it to another service.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/controller/key",
    tag = "controller",
    operation_id = "getControllerKey",
    extensions(("x-stability" = json!("experimental"))),
    params(Chosen),
    responses(
        (status = BAD_REQUEST, description = "Not a device's link (`bad_request`)"),
        (status = OK, description = "The key", body = KeyDto),
        (status = CONFLICT, description = "No OSRP device is connected (`not_connected`), or no \
            key of it is kept (`no_device_key`). \
            For a device found (`device`): another computer holds it (`device_held`), or it is \
            the track profile's device (`profile_device`)"),
        NeedsLogin,
    )
)]
async fn export_key(
    State(state): State<ControllerState>,
    Query(chosen): Query<Chosen>,
    headers: HeaderMap,
) -> ApiResult<Json<KeyDto>> {
    with_role(&state, &headers, Role::Admin, move |state, _| {
        let osrp = device_for(state, &choose(&state.app, chosen.device.as_deref())?)?;
        let key =
            stored_key(state, &osrp.hello().uid)?.ok_or(ApiError::Code(ErrorCode::NoDeviceKey))?;
        Ok(Json(KeyDto { key: key.to_hex() }))
    })
    .await
}

/// Clear the OSRP device's key
///
/// Clears the key on the device with `KEY clear`, proved with the kept
/// key, and forgets it. Only over a serial link (USB), only in setup.
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/controller/key",
    tag = "controller",
    operation_id = "clearControllerKey",
    extensions(("x-stability" = json!("experimental"))),
    params(Chosen),
    responses(
        (status = BAD_REQUEST, description = "Not a device's link (`bad_request`)"),
        (status = NO_CONTENT, description = "Cleared and forgotten"),
        (status = CONFLICT, description = "A run is under way or the start lights count down \
            (`not_in_setup`), a firmware update runs (`update_running`), no OSRP device is connected (`not_connected`), not over a serial \
            link (`insecure_link`), no key of it is kept (`no_device_key`), or the device has \
            another key (`device_has_key`). \
            For a device found (`device`): another computer holds it (`device_held`), or it is \
            the track profile's device (`profile_device`)"),
        (status = BAD_GATEWAY, description = "The device refused or did not answer \
            (`device_refused`)"),
        NeedsLogin,
    )
)]
async fn clear_key(
    State(state): State<ControllerState>,
    Query(chosen): Query<Chosen>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    with_role(&state, &headers, Role::Admin, move |state, _| {
        let osrp = device_to_change(state, &choose(&state.app, chosen.device.as_deref())?)?;
        let uid = osrp.hello().uid;
        if keys_of(state, &uid)?.is_empty() {
            return Err(ApiError::Code(ErrorCode::NoDeviceKey));
        }
        with_keys(state, &uid, |key| match key {
            Some(key) => osrp.clear_key(key),
            None => Err(SettingsError::NoKey),
        })?;
        forget(state, &uid)?;
        tracing::info!("OSRP device {uid}: key cleared");
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

fn forget(state: &ControllerState, uid: &str) -> Result<(), ApiError> {
    let db = state.db.lock_or_recover();
    db.forget_device_key(uid)
        .and_then(|_| db.forget_pending_device_keys(uid))
        .map_err(|error| {
            tracing::error!("{error}");
            ApiError::Code(ErrorCode::Internal)
        })?;
    Ok(())
}

/// Keep a key the OSRP device has
///
/// Keeps the key given for the connected device, which has it already
/// (e.g. set by another service); nothing goes to the device.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/controller/key/stored",
    tag = "controller",
    operation_id = "storeControllerKey",
    extensions(("x-stability" = json!("experimental"))),
    params(Chosen),
    request_body = KeyDto,
    responses(
        (status = NO_CONTENT, description = "Kept"),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or no key \
            of 64 hex digits (`invalid_key`)"),
        (status = CONFLICT, description = "No OSRP device is connected (`not_connected`). \
            For a device found (`device`): another computer holds it (`device_held`), or it is \
            the track profile's device (`profile_device`)"),
        NeedsLogin,
    )
)]
async fn store_key(
    State(state): State<ControllerState>,
    Query(chosen): Query<Chosen>,
    headers: HeaderMap,
    body: Result<Json<KeyDto>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let Json(body) = body?;
    with_role(&state, &headers, Role::Admin, move |state, _| {
        let key = key_of(&body.key)?;
        let osrp = device_for(state, &choose(&state.app, chosen.device.as_deref())?)?;
        keep_key(state, &osrp.hello().uid, &key)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Forget the kept key of the OSRP device
///
/// Forgets the key kept for the connected device; the device keeps it.
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/controller/key/stored",
    tag = "controller",
    operation_id = "forgetControllerKey",
    extensions(("x-stability" = json!("experimental"))),
    params(Chosen),
    responses(
        (status = BAD_REQUEST, description = "Not a device's link (`bad_request`)"),
        (status = NO_CONTENT, description = "Forgotten, or none was kept"),
        (status = CONFLICT, description = "No OSRP device is connected (`not_connected`). \
            For a device found (`device`): another computer holds it (`device_held`), or it is \
            the track profile's device (`profile_device`)"),
        NeedsLogin,
    )
)]
async fn forget_key(
    State(state): State<ControllerState>,
    Query(chosen): Query<Chosen>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    with_role(&state, &headers, Role::Admin, move |state, _| {
        let osrp = device_for(state, &choose(&state.app, chosen.device.as_deref())?)?;
        forget(state, &osrp.hello().uid)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// What a firmware image is, held against the connected device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = FirmwareCheck)]
pub struct FirmwareCheck {
    /// The image's size in bytes.
    pub size: u64,
    /// The largest image the device takes.
    #[schema(required = true)]
    pub max: Option<u64>,
    /// Whether the device takes an image of this size.
    pub fits: bool,
    /// What the image says about itself.
    pub image: ImageInfo,
    /// The device's board and firmware now.
    pub board: String,
    pub firmware: String,
    /// Whether the image's chip fits the board; `null` if it cannot be told.
    #[schema(required = true)]
    pub board_matches: Option<bool>,
    /// The SHA-256 of the image, upper-case hex.
    pub sha256: String,
}

/// The image of an upload, read only once an administrator is logged in
/// and no other image is being taken in (`update_running`), so that
/// nobody else can make the service hold large bodies.
/// How long an upload of an image may take.
const UPLOAD_TIME: Duration = Duration::from_secs(300);

async fn image_body(
    state: &ControllerState,
    headers: &HeaderMap,
    body: Body,
) -> Result<(Bytes, tokio::sync::OwnedSemaphorePermit), ApiError> {
    with_role(state, headers, Role::Admin, |_, _| Ok(())).await?;
    let permit = state
        .uploads
        .clone()
        .try_acquire_owned()
        .map_err(|_| ApiError::Code(ErrorCode::UpdateRunning))?;
    // A stalled upload must not hold the permit for ever.
    let read = tokio::time::timeout(UPLOAD_TIME, axum::body::to_bytes(body, MAX_IMAGE_BYTES));
    let bytes = match read.await {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(error)) => {
            let too_large = std::error::Error::source(&error)
                .is_some_and(|source| source.is::<http_body_util::LengthLimitError>())
                || error.into_inner().is::<http_body_util::LengthLimitError>();
            return Err(ApiError::Code(if too_large {
                ErrorCode::ImageTooLarge
            } else {
                tracing::debug!("firmware image not taken in whole");
                ErrorCode::BadRequest
            }));
        }
        Err(_) => {
            tracing::debug!("firmware image upload stalled");
            return Err(ApiError::Code(ErrorCode::BadRequest));
        }
    };
    Ok((bytes, permit))
}

/// Check a firmware image
///
/// Says what the image file is (size, and where the image says so, its
/// version, project and chip) and whether it fits the connected device;
/// nothing goes to the device.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/controller/firmware/check",
    tag = "controller",
    operation_id = "checkControllerFirmware",
    extensions(("x-stability" = json!("experimental"))),
    params(Chosen),
    request_body(description = "The image file", content(("application/octet-stream"))),
    responses(
        (status = OK, description = "What the image is", body = FirmwareCheck),
        (status = BAD_REQUEST, description = "No image, or the upload broke off or took longer \
            than five minutes (`bad_request`)"),
        (status = CONFLICT, description = "No OSRP device is connected (`not_connected`), it \
            cannot be updated over the connection (`unsupported`), or another upload runs \
            (`update_running`). \
            For a device found (`device`): another computer holds it (`device_held`), or it is \
            the track profile's device (`profile_device`)"),
        (status = PAYLOAD_TOO_LARGE, description = "Larger than 16 MiB (`image_too_large`)"),
        NeedsLogin,
    )
)]
async fn check_firmware(
    State(state): State<ControllerState>,
    Query(chosen): Query<Chosen>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<Json<FirmwareCheck>> {
    let (body, _upload) = image_body(&state, &headers, body).await?;
    with_role(&state, &headers, Role::Admin, move |state, _| {
        let osrp = device_for(state, &choose(&state.app, chosen.device.as_deref())?)?;
        Ok(Json(check(&osrp, &body)?))
    })
    .await
}

fn check(osrp: &OsrpController, image: &[u8]) -> Result<FirmwareCheck, ApiError> {
    if image.is_empty() {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    }
    if !osrp.has("update") {
        return Err(ApiError::Code(ErrorCode::Unsupported));
    }
    let hello = osrp.hello();
    let info = inspect(image);
    let max = osrp.update_max().map(|max| max as u64);
    Ok(FirmwareCheck {
        size: image.len() as u64,
        max,
        fits: max.is_none_or(|max| image.len() as u64 <= max),
        board_matches: fits_board(&info, &hello.board),
        image: info,
        board: hello.board,
        firmware: hello.firmware,
        sha256: slotpilot_cc_osrp::auth::sha256_hex(image),
    })
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct UpdateQuery {
    /// The image's version as the file's name says; the image's own, where
    /// it has one, counts instead.
    version: Option<String>,
    /// A device found, by its `link`; the device of the chosen track
    /// profile if left out.
    device: Option<String>,
}

/// Update the OSRP device's firmware
///
/// Begins updating the connected device with the image: `UPDATE BEGIN`
/// proved with the kept key over the image's SHA-256, the image in blocks,
/// `END`, `APPLY`; the device then restarts with it and the service
/// connects again. If the connection breaks meanwhile, the update begins
/// again. `GET` follows it. Only in setup; each command checks that again.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/controller/firmware",
    tag = "controller",
    operation_id = "updateControllerFirmware",
    extensions(("x-stability" = json!("experimental"))),
    params(UpdateQuery),
    request_body(description = "The image file", content(("application/octet-stream"))),
    responses(
        (status = ACCEPTED, description = "The update has begun"),
        (status = BAD_REQUEST, description = "No image, or the upload broke off or took longer \
            than five minutes (`bad_request`)"),
        (status = CONFLICT, description = "A run is under way or the start lights count down \
            (`not_in_setup`), a firmware update runs (`update_running`), no OSRP device is connected (`not_connected`), it cannot be updated \
            over the connection (`unsupported`), no key of it is kept (`no_device_key`), an \
            update or another upload runs (`update_running`), the image mark names \
            another board (`wrong_board`), the firmware it runs is still on trial \
            (`firmware_on_trial`), or the image cannot be sent as an update, as an \
            Arduino Due image linked to be flashed by cable (`not_update_image`). \
            For a device found (`device`): another computer holds it (`device_held`), or it is \
            the track profile's device (`profile_device`)"),
        (status = PAYLOAD_TOO_LARGE, description = "Larger than 16 MiB or than the device takes \
            (`image_too_large`)"),
        NeedsLogin,
    )
)]
async fn update_firmware(
    State(state): State<ControllerState>,
    headers: HeaderMap,
    Query(query): Query<UpdateQuery>,
    body: Body,
) -> ApiResult<StatusCode> {
    let (body, _upload) = image_body(&state, &headers, body).await?;
    with_role(&state, &headers, Role::Admin, move |state, _| {
        let choice = choose(&state.app, query.device.as_deref())?;
        let osrp = device_to_change(state, &choice)?;
        let checked = check(&osrp, &body)?;
        if !checked.fits {
            return Err(ApiError::Code(ErrorCode::ImageTooLarge));
        }
        // An image whose image mark names another board is refused; one
        // of another chip only warned of.
        if checked.image.board.is_some() && checked.board_matches == Some(false) {
            return Err(ApiError::Code(ErrorCode::WrongBoard));
        }
        if checked.image.update_image == Some(false) {
            return Err(ApiError::Code(ErrorCode::NotUpdateImage));
        }
        // A firmware still on trial takes no update (section 8).
        let on_trial = osrp
            .request(message::Command::Info, INFO_WAIT)
            .ok()
            .and_then(|answer| message::Info::from_fields(&answer.fields).ok())
            .map_or(osrp.hello().trial, |info| info.trial);
        if on_trial {
            return Err(ApiError::Code(ErrorCode::FirmwareOnTrial));
        }
        let uid = osrp.hello().uid;
        let keys = keys_of(state, &uid)?;
        if keys.is_empty() {
            return Err(ApiError::Code(ErrorCode::NoDeviceKey));
        }
        let db = state.db.clone();
        let job = UpdateJob {
            image: body.to_vec(),
            image_version: checked.image.version,
            named_version: query.version,
            keys,
            key_found: Box::new(move |key| key_found(&db, &uid, key)),
            guard: in_setup(&state.app),
        };
        let (source, target) = match choice {
            // The job keeps the device's link, whichever device is the
            // main one meanwhile.
            Choice::Profile(id) => (
                link_source(link_of(&state.app, &id)?),
                Some(profile_link(&id)),
            ),

            Choice::Found(target) => {
                let link = target.link();
                (found_source(&state.found_devices, target), Some(link))
            }
        };
        if !state.firmware.start(source, target, osrp, job) {
            return Err(ApiError::Code(ErrorCode::UpdateRunning));
        }
        Ok(StatusCode::ACCEPTED)
    })
    .await
}

/// How the firmware update stands
///
/// The last update, also from before a restart of the service: running
/// with its progress, on trial, done with the firmware the device reports
/// now, or failed and why (`interrupted` if the service stopped while it
/// sent the image).
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/controller/firmware",
    tag = "controller",
    operation_id = "getControllerFirmwareUpdate",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The update", body = UpdateStatus), NeedsLogin)
)]
async fn firmware_status(
    State(state): State<ControllerState>,
    headers: HeaderMap,
) -> ApiResult<Json<UpdateStatus>> {
    with_role(&state, &headers, Role::Admin, move |state, _| {
        Ok(Json(state.firmware.status()))
    })
    .await
}

/// Restart the OSRP device into its bootloader
///
/// `BOOTLOADER`, proved with the kept key: the device restarts into its
/// maker's bootloader, e.g. to be flashed over USB, and speaks no OSRP
/// until its firmware starts again. Only in setup.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/controller/bootloader",
    tag = "controller",
    operation_id = "restartControllerIntoBootloader",
    extensions(("x-stability" = json!("experimental"))),
    params(Chosen),
    responses(
        (status = BAD_REQUEST, description = "Not a device's link (`bad_request`)"),
        (status = NO_CONTENT, description = "The device restarts into its bootloader"),
        (status = CONFLICT, description = "A run is under way or the start lights count down \
            (`not_in_setup`), a firmware update runs (`update_running`), no OSRP device is connected (`not_connected`), it has no bootloader \
            to restart into (`unsupported`), no key of it is kept (`no_device_key`), or it has \
            another key (`device_has_key`) or none (`device_has_no_key`). \
            For a device found (`device`): another computer holds it (`device_held`), or it is \
            the track profile's device (`profile_device`)"),
        (status = BAD_GATEWAY, description = "The device refused or did not answer \
            (`device_refused`)"),
        NeedsLogin,
    )
)]
async fn bootloader(
    State(state): State<ControllerState>,
    Query(chosen): Query<Chosen>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    with_role(&state, &headers, Role::Admin, move |state, _| {
        let osrp = device_to_change(state, &choose(&state.app, chosen.device.as_deref())?)?;
        if !osrp.has("bootloader") {
            return Err(ApiError::Code(ErrorCode::Unsupported));
        }
        let uid = osrp.hello().uid;
        if keys_of(state, &uid)?.is_empty() {
            return Err(ApiError::Code(ErrorCode::NoDeviceKey));
        }
        let guard = in_setup(&state.app);
        with_keys(state, &uid, |key| match key {
            Some(key) => osrp.bootloader(key, Some(guard.clone())),
            None => Err(SettingsError::NoKey),
        })?;
        tracing::info!(
            "OSRP device {}: restarted into its bootloader",
            osrp.hello().uid
        );
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::Mutex;
    use std::sync::atomic::Ordering;

    use axum::Router;
    use axum::body::Body;

    use axum::http::{Method, StatusCode, header};
    use serde_json::{Value, json};
    use slotpilot_cc_osrp::fake::{FakeDevice, FakeState};
    use slotpilot_cc_osrp::line::Line;
    use slotpilot_cc_wiring::{Input, LaneConfig, Level, WiringConfig};
    use slotpilot_store::Database;
    use tempfile::TempDir;
    use tower::ServiceExt;

    use super::*;
    use crate::test_support::{self, Login};

    use crate::app::tests::app;
    use crate::connector::Device;
    use crate::openapi::assert_matches;

    struct Fixture {
        /// The devices found, on fake ports and a fake network.
        reach: Arc<crate::osrp_devices::tests::FakeReach>,
        service: Router,
        app: App,
        admin: String,
        race_control: String,
        db: Arc<Mutex<Database>>,
        _folder: TempDir,
    }

    fn fixture() -> Fixture {
        fixture_with(|_| {})
    }

    /// As `fixture`, with the database prepared first, as a service
    /// restarted finds it.
    fn fixture_with(prepare: impl FnOnce(&mut Database)) -> Fixture {
        let (app, _events, folder) = app();
        let auth = Auth::new(Database::open_in_memory().unwrap());
        let admin = auth.setup("Anna", "anna-password").unwrap().token;
        auth.create_user(Some(&admin), "Bert", "bert-password", Role::RaceControl)
            .unwrap();
        let race_control = auth
            .login("Bert", "bert-password", IpAddr::V4(Ipv4Addr::LOCALHOST))
            .unwrap()
            .token;
        let mut db = Database::open_in_memory().unwrap();
        prepare(&mut db);
        let db = Arc::new(Mutex::new(db));
        let reach = Arc::new(crate::osrp_devices::tests::FakeReach::default());
        Fixture {
            reach: reach.clone(),
            service: router(ControllerState::new(auth, app.clone(), db.clone(), reach))
                .split_for_parts()
                .0,
            app,
            admin,
            race_control,
            db,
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
            test_support::call(&self.service, method, path, token, body).await
        }

        /// Connects a fake OSRP device with settings on a serial port.
        fn connect_device(&self) -> (slotpilot_cc_osrp::Osrp, Arc<Mutex<FakeState>>) {
            self.connect_with(|_| {})
        }

        /// As `connect_device`, with the fake device changed first.
        fn connect_with(
            &self,
            change: impl FnOnce(&mut FakeState),
        ) -> (slotpilot_cc_osrp::Osrp, Arc<Mutex<FakeState>>) {
            self.connect_on(&self.app.link(), "COM3", change)
        }

        /// As `connect_with`, on `link` at the serial port `port`.
        fn connect_on(
            &self,
            link: &crate::connector::Link,
            port: &str,
            change: impl FnOnce(&mut FakeState),
        ) -> (slotpilot_cc_osrp::Osrp, Arc<Mutex<FakeState>>) {
            let (device, fake) = FakeDevice::new();
            change(&mut fake.lock().unwrap());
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
            link.connect_osrp(Device::Osrp(port.into()), osrp.controller.clone());
            (osrp, fake)
        }

        /// Connects again to the fake device `fake`, as the service does
        /// after it restarted.
        /// It goes on with the session the device still has, as the
        /// service does with the id it kept.
        fn reconnect(&self, fake: &Arc<Mutex<FakeState>>) -> slotpilot_cc_osrp::Osrp {
            self.reconnect_on(&self.app.link(), "COM3", fake)
        }

        /// As `reconnect`, on `link` at the serial port `port`.
        fn reconnect_on(
            &self,
            link: &crate::connector::Link,
            port: &str,
            fake: &Arc<Mutex<FakeState>>,
        ) -> slotpilot_cc_osrp::Osrp {
            let kept = {
                let fake = fake.lock().unwrap();
                fake.session
                    .clone()
                    .map(|session| slotpilot_cc_osrp::PriorSession {
                        uid: fake.uid.clone(),
                        session,
                    })
            };
            let stream = FakeDevice::connect(fake).unwrap();
            let config = WiringConfig::new(vec![LaneConfig::new(
                Input {
                    number: 1,
                    active: Level::Low,
                },
                None,
            )]);
            let osrp = slotpilot_cc_osrp::start_session(
                stream,
                config,
                slotpilot_cc_osrp::Timing::default(),
                None,
                kept.as_ref(),
            )
            .unwrap();
            osrp.controller.set_transport(Transport::Serial);
            link.connect_osrp(Device::Osrp(port.into()), osrp.controller.clone());
            osrp
        }

        /// As `reconnect`, but a break is bridged by resuming the
        /// session, as the service's own connection does.
        fn reconnect_resuming(&self, fake: &Arc<Mutex<FakeState>>) -> slotpilot_cc_osrp::Osrp {
            let stream = FakeDevice::connect(fake).unwrap();
            let again = fake.clone();
            let reopen: slotpilot_cc_osrp::Reopen<FakeDevice> = Box::new(move || {
                FakeDevice::connect(&again).map_err(slotpilot_cc_osrp::OpenError::Connect)
            });
            let config = WiringConfig::new(vec![LaneConfig::new(
                Input {
                    number: 1,
                    active: Level::Low,
                },
                None,
            )]);
            let osrp = slotpilot_cc_osrp::start_resuming(
                stream,
                reopen,
                config,
                slotpilot_cc_osrp::Timing::default(),
                None,
            )
            .unwrap();
            osrp.controller.set_transport(Transport::Serial);
            self.app
                .link()
                .connect_osrp(Device::Osrp("COM3".into()), osrp.controller.clone());
            osrp
        }

        fn keep_key(&self, key: &Key) {
            self.db
                .lock()
                .unwrap()
                .set_device_key("F00D", &key.to_hex(), 1)
                .unwrap();
        }

        /// Sends a raw body.
        async fn send_bytes(&self, path: &str, body: Vec<u8>) -> (StatusCode, Value) {
            let request = test_support::request(Method::POST, path, Some(self.admin.as_str()))
                .header(header::CONTENT_TYPE, "application/octet-stream")
                .body(Body::from(body))
                .unwrap();
            let reply = test_support::send(&self.service, request).await;
            let json = serde_json::from_slice(&reply.bytes).unwrap_or(Value::Null);
            (reply.status, json)
        }
    }

    #[tokio::test]
    async fn only_administrators_see_the_device_and_its_settings() {
        let f = fixture();
        let (status, _) = f.send(None, Method::GET, "/api/controller", None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, _) = f
            .send(Some(&f.race_control), Method::GET, "/api/controller", None)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, json) = f
            .send(Some(&f.admin), Method::GET, "/api/controller", None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            json,
            json!({
                "kind": "simulator",
                "device": null,
                "may_change": true,
                "held_elsewhere": false,
                "chosen": null,
                "profile_device": "simulator",
                "profile_name": "Simulator",
            })
        );
        let (_osrp, _fake) = f.connect_device();
        let (status, json) = f
            .send(Some(&f.admin), Method::GET, "/api/controller", None)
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
    async fn administrators_change_settings_and_race_control_changes_none() {
        let f = fixture();
        let (_osrp, fake) = f.connect_device();
        let path = "/api/controller/settings";
        let change = |key: &str, value: &str| Some(json!({"changes": {key: value}}));
        // Race control changes nothing there, not even what the device
        // does not protect.
        let (status, _) = f
            .send(
                Some(&f.race_control),
                Method::PUT,
                path,
                change("brightness", "80"),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert!(fake.lock().unwrap().settings[1].contains(&"value=60".to_owned()));
        let token = Some(f.admin.as_str());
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
        let token = Some(f.admin.as_str());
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

    #[tokio::test]
    async fn administrators_name_the_device() {
        let f = fixture();
        let path = "/api/controller/name";
        let body = |name: &str| Some(json!({ "name": name }));
        let (status, json) = f
            .send(Some(&f.admin), Method::PUT, path, body("Bahn"))
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("not_connected"))
        );
        // A device that stores nothing takes no name.
        let (osrp, _) = f.connect_device();
        let (status, json) = f
            .send(Some(&f.admin), Method::PUT, path, body("Bahn"))
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("unsupported"))
        );
        drop(osrp);
        let (_osrp, fake) = f.connect_with(|fake| fake.caps.push("persist".into()));
        let (status, _) = f
            .send(Some(&f.race_control), Method::PUT, path, body("Bahn"))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, json) = f
            .send(Some(&f.admin), Method::PUT, path, body("a\"b"))
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::BAD_REQUEST, &json!("invalid_device_name"))
        );
        let (status, _) = f
            .send(Some(&f.admin), Method::PUT, path, body("  Keller Bahn "))
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(fake.lock().unwrap().device_name, "Keller Bahn");
        let (_, page) = f
            .send(Some(&f.admin), Method::GET, "/api/controller", None)
            .await;
        assert_eq!(page["device"]["name"], "Keller Bahn");
    }

    #[tokio::test]
    async fn the_page_says_when_another_host_holds_the_device() {
        let f = fixture();
        f.app.link().held_by_another();
        let (_, page) = f
            .send(Some(&f.admin), Method::GET, "/api/controller", None)
            .await;
        assert_eq!(page["held_elsewhere"], true);
        assert_eq!(page["device"], Value::Null);
    }

    #[tokio::test]
    async fn devices_found_are_listed_and_a_found_device_is_set_up_through_a_session_of_its_own() {
        let f = fixture();
        let (_osrp, profile) = f.connect_device();
        let other = crate::osrp_devices::tests::fake_device("5BA2");
        let held = crate::osrp_devices::tests::fake_device("7C1F");
        held.lock().unwrap().held_elsewhere = true;
        {
            let mut ports = f.reach.ports.lock().unwrap();
            ports.insert("COM3".into(), profile.clone());
            ports.insert("COM7".into(), other.clone());
            f.reach
                .network
                .lock()
                .unwrap()
                .insert("7C1F".into(), held.clone());
        }
        let admin = Some(f.admin.as_str());
        let (status, _) = f
            .send(
                Some(&f.race_control),
                Method::GET,
                "/api/controller/devices",
                None,
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, found) = f
            .send(admin, Method::GET, "/api/controller/devices", None)
            .await;
        assert_eq!(status, StatusCode::OK);
        let by_link = |link: &str| {
            found
                .as_array()
                .unwrap()
                .iter()
                .find(|device| device["link"] == link)
                .cloned()
                .unwrap_or_else(|| panic!("{link} not in {found}"))
        };
        let own = by_link("serial:COM3");
        assert_eq!(
            (&own["profile"], &own["uid"], &own["held"]),
            (&json!(true), &json!("F00D"), &json!(true))
        );
        // A serial port is not known to have an OSRP device until opened.
        let port = by_link("serial:COM7");
        assert_eq!(
            (&port["uid"], &port["held"], &port["safe"]),
            (&Value::Null, &Value::Null, &Value::Null)
        );
        assert_eq!(port["usb"]["product"], "Pico 2");
        assert_eq!(port["usb"]["vid"], 0x2E8A);
        // A device on the network, as its announcement says.
        let announced = by_link("tcp:7C1F");
        assert_eq!(
            (
                &announced["name"],
                &announced["firmware"],
                &announced["proto"]
            ),
            (&json!("Keller"), &json!("1.2.0"), &json!("1.0"))
        );
        assert_eq!(announced["held"], Value::Null);
        assert_eq!(announced["address"], "192.0.2.7:7350");
        let schema =
            json!({"type": "array", "items": {"$ref": "#/components/schemas/FoundDevice"}});
        assert_matches(schema, &found);
        // Listing connected to no device, not even the track profile's.
        assert_eq!(f.reach.opened.load(Ordering::SeqCst), 0);
        for fake in [&profile, &other, &held] {
            assert_eq!(fake.lock().unwrap().received_starting("INFO").len(), {
                usize::from(Arc::ptr_eq(fake, &profile))
            });
        }
        // Nor does the page's summary of the track profile's device ask it.
        let (status, page) = f
            .send(admin, Method::GET, "/api/controller?brief=true", None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(page["device"]["uid"], "F00D");
        assert_eq!(profile.lock().unwrap().received_starting("INFO").len(), 1);

        // The found device, through a session of its own.
        let (status, page) = f
            .send(
                admin,
                Method::GET,
                "/api/controller?device=serial:COM7",
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert_eq!(page["chosen"], "serial:COM7");
        assert_eq!(page["kind"], "osrp_serial");
        assert_eq!(page["device"]["uid"], "5BA2");
        assert_eq!(page["device"]["port"], "COM7");
        assert_matches(
            json!({"$ref": "#/components/schemas/ControllerPage"}),
            &page,
        );
        let (status, _) = f
            .send(
                admin,
                Method::PUT,
                "/api/controller/settings?device=serial:COM7",
                Some(json!({"changes": {"brightness": "80"}})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert!(other.lock().unwrap().settings[0].contains(&"value=80".to_owned()));
        assert!(profile.lock().unwrap().settings[1].contains(&"value=60".to_owned()));
        let (status, _) = f
            .send(
                admin,
                Method::POST,
                "/api/controller/key?device=serial:COM7",
                Some(json!({})),
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert!(f.db.lock().unwrap().device_key("5BA2").unwrap().is_some());
        {
            let other = other.lock().unwrap();
            assert!(other.key.is_some());
            for never in ["CFG", "START", "OUT"] {
                assert!(other.received_starting(never).is_empty(), "{never}");
            }
            assert_eq!(other.received_starting("HELLO").len(), 1, "one session");
        }
        let (_, found) = f
            .send(admin, Method::GET, "/api/controller/devices", None)
            .await;
        let managed = found
            .as_array()
            .unwrap()
            .iter()
            .find(|device| device["link"] == "serial:COM7")
            .unwrap();
        assert_eq!(
            (&managed["managed"], &managed["uid"], &managed["held"]),
            (&json!(true), &json!("5BA2"), &json!(true))
        );

        // The track profile's device, named by its port, is the race's.
        let (_, page) = f
            .send(
                admin,
                Method::GET,
                "/api/controller?device=serial:COM3",
                None,
            )
            .await;
        assert_eq!(
            (&page["chosen"], &page["device"]["uid"]),
            (&Value::Null, &json!("F00D"))
        );

        // Another computer holds the one on the network: never greeted.
        let (status, json) = f
            .send(admin, Method::GET, "/api/controller?device=tcp:7C1F", None)
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("device_held"))
        );
        assert!(held.lock().unwrap().received_starting("HELLO").is_empty());
        let (status, _) = f
            .send(admin, Method::GET, "/api/controller?device=usb:1", None)
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn a_device_on_the_network_is_managed_by_its_address() {
        let f = fixture();
        let (_osrp, _profile) = f.connect_device();
        let other = crate::osrp_devices::tests::fake_device("5BA2");
        f.reach
            .network
            .lock()
            .unwrap()
            .insert("192.0.2.9:7350".into(), other.clone());
        let admin = Some(f.admin.as_str());
        let (status, page) = f
            .send(
                admin,
                Method::GET,
                "/api/controller?device=tcp:192.0.2.9:7350",
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert_eq!(page["chosen"], "tcp:192.0.2.9:7350");
        assert_eq!(page["kind"], "osrp_tcp");
        assert_eq!(page["device"]["uid"], "5BA2");
        let (status, _) = f
            .send(
                admin,
                Method::PUT,
                "/api/controller/settings?device=tcp:192.0.2.9:7350",
                Some(json!({"changes": {"brightness": "80"}})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert!(other.lock().unwrap().settings[0].contains(&"value=80".to_owned()));
        let (status, _) = f
            .send(
                admin,
                Method::GET,
                "/api/controller?device=tcp:192.0.2.9:0",
                None,
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn the_track_profile_device_gets_no_session_of_its_own_however_it_is_named() {
        let f = fixture();
        let (_osrp, profile) = f.connect_device();
        // The same device on another name, e.g. a link to its port.
        f.reach
            .ports
            .lock()
            .unwrap()
            .insert("COM9".into(), profile.clone());
        let hellos = profile.lock().unwrap().received_starting("HELLO").len();
        let (status, json) = f
            .send(
                Some(&f.admin),
                Method::GET,
                "/api/controller?device=serial:COM9",
                None,
            )
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("profile_device"))
        );
        assert_eq!(
            profile.lock().unwrap().received_starting("HELLO").len(),
            hellos
        );
        // Named by its port in another case, as Windows allows.
        let (_, page) = f
            .send(
                Some(&f.admin),
                Method::GET,
                "/api/controller?device=serial:com3",
                None,
            )
            .await;
        assert_eq!(page["chosen"], Value::Null);
    }

    /// A track with two OSRP devices on serial ports: the main one on
    /// COM3, the pit lane's on COM4.
    const TWO_OSRP_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Two OSRP devices",
        "grid": "past_line",
        "devices": [{"id": "start", "name": "Start", "main": true,
                     "connection": {"kind": "osrp_serial", "port": "COM3"}},
                    {"id": "pit", "name": "Pit lane",
                     "connection": {"kind": "osrp_serial", "port": "COM4"}}],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05,
             "sensor": {"device": "start", "input": 1, "active": "low"}},
            {"color": "#ef4444", "min_lap_s": 0.05,
             "sensor": {"device": "start", "input": 2, "active": "low"}}
        ]

    }"##;

    /// The fake devices of `TWO_OSRP_TRACK` connected: the main one
    /// (`F00D`) and the pit lane's (`B0A7`, changed by `change` first).
    #[allow(clippy::type_complexity)]
    fn two_devices(
        f: &Fixture,
        change: impl FnOnce(&mut FakeState),
    ) -> (
        [slotpilot_cc_osrp::Osrp; 2],
        Arc<Mutex<FakeState>>,
        Arc<Mutex<FakeState>>,
    ) {
        std::fs::write(f._folder.path().join("tracks/two.json"), TWO_OSRP_TRACK).unwrap();
        let staff = Some(Role::RaceControl);
        f.app
            .handle(r#"{"type":"reload_profiles"}"#, staff)
            .unwrap();
        f.app
            .handle(r#"{"type":"select_track","id":"two"}"#, staff)
            .unwrap();
        let link = |id: &str| {
            f.app
                .links()
                .get(&slotpilot_store::DeviceId::new(id).unwrap())
                .unwrap()
        };
        let (main, start) = f.connect_on(&link("start"), "COM3", |_| {});
        let (second, pit) = f.connect_on(&link("pit"), "COM4", |fake| {
            fake.uid = "B0A7".into();
            change(fake);
        });
        ([main, second], start, pit)
    }

    #[tokio::test]
    async fn every_osrp_device_of_the_track_profile_is_listed_and_set_up() {
        let f = fixture();
        let (_osrp, start, pit) = two_devices(&f, |_| {});
        let admin = Some(f.admin.as_str());
        let (status, found) = f
            .send(admin, Method::GET, "/api/controller/devices", None)
            .await;
        assert_eq!(status, StatusCode::OK);
        let profile: Vec<_> = found
            .as_array()
            .unwrap()
            .iter()
            .take_while(|device| device["profile"] == true)
            .map(|device| {
                (
                    device["link"].clone(),
                    device["profile_device"].clone(),
                    device["profile_name"].clone(),
                    device["uid"].clone(),
                    device["port"].clone(),
                    device["held"].clone(),
                )
            })
            .collect();
        assert_eq!(
            profile,
            vec![
                (
                    json!("profile:start"),
                    json!("start"),
                    json!("Start"),
                    json!("F00D"),
                    json!("COM3"),
                    json!(true)
                ),
                (
                    json!("profile:pit"),
                    json!("pit"),
                    json!("Pit lane"),
                    json!("B0A7"),
                    json!("COM4"),
                    json!(true)
                ),
            ]
        );
        let schema =
            json!({"type": "array", "items": {"$ref": "#/components/schemas/FoundDevice"}});
        assert_matches(schema, &found);

        let (status, page) = f
            .send(
                admin,
                Method::GET,
                "/api/controller?device=profile:pit",
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert_eq!(page["device"]["uid"], "B0A7");
        assert_eq!(page["kind"], "osrp_serial");
        assert_eq!(page["profile_device"], "pit");
        assert_eq!(page["profile_name"], "Pit lane");
        assert_matches(
            json!({"$ref": "#/components/schemas/ControllerPage"}),
            &page,
        );
        // Without a device named, the main device as before.
        let (_, page) = f.send(admin, Method::GET, "/api/controller", None).await;
        assert_eq!(page["device"]["uid"], "F00D");
        assert_eq!(page["profile_device"], "start");

        let (status, json) = f
            .send(
                admin,
                Method::PUT,
                "/api/controller/settings?device=profile:pit",
                Some(json!({"changes": {"brightness": "30"}})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{json}");
        assert!(
            !pit.lock()
                .unwrap()
                .received_starting("SET brightness")
                .is_empty(),
            "the pit lane's device is set up"
        );
        assert!(
            start
                .lock()
                .unwrap()
                .received_starting("SET brightness")
                .is_empty()
        );

        let (status, json) = f
            .send(
                admin,
                Method::GET,
                "/api/controller?device=profile:nope",
                None,
            )
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::BAD_REQUEST, &json!("bad_request"))
        );
    }

    #[tokio::test]
    async fn no_device_of_the_track_profile_gets_a_second_session() {
        let f = fixture();
        let (_osrp, _start, pit) = two_devices(&f, |_| {});
        // The pit lane's device on another name, and on the network.
        f.reach
            .ports
            .lock()
            .unwrap()
            .insert("COM9".into(), pit.clone());
        f.reach
            .network
            .lock()
            .unwrap()
            .insert("B0A7".into(), pit.clone());
        let hellos = pit.lock().unwrap().received_starting("HELLO").len();
        let admin = Some(f.admin.as_str());
        let (status, json) = f
            .send(
                admin,
                Method::GET,
                "/api/controller?device=serial:COM9",
                None,
            )
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("profile_device"))
        );
        assert_eq!(pit.lock().unwrap().received_starting("HELLO").len(), hellos);
        // Named by its port or uid, it is managed through its own link.
        for link in ["serial:com4", "tcp:B0A7", "ble:b0a7"] {
            let (status, page) = f
                .send(
                    admin,
                    Method::GET,
                    &format!("/api/controller?device={link}"),
                    None,
                )
                .await;
            assert_eq!(status, StatusCode::OK, "{link}: {page}");
            assert_eq!(page["profile_device"], "pit", "{link}");
            assert_eq!(page["device"]["uid"], "B0A7", "{link}");
        }
        assert_eq!(pit.lock().unwrap().received_starting("HELLO").len(), hellos);
        // Found on the network, it is listed as the profile's device.
        let (_, found) = f
            .send(admin, Method::GET, "/api/controller/devices", None)
            .await;
        let announced = found
            .as_array()
            .unwrap()
            .iter()
            .find(|device| device["link"] == "tcp:B0A7")
            .unwrap();
        assert_eq!(announced["profile"], true);
        assert_eq!(announced["profile_device"], "pit");
    }

    #[tokio::test]
    async fn the_firmware_of_a_further_device_is_updated_through_its_own_link() {
        let f = fixture();
        let (_osrp, start, pit) = two_devices(&f, updatable);
        f.db.lock()
            .unwrap()
            .set_device_key("B0A7", &key1().to_hex(), 1)
            .unwrap();
        let (status, json) = f
            .send_bytes(
                "/api/controller/firmware?device=profile:pit",
                versioned_image(),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{json}");
        until_fake(&pit, |fake| fake.firmware == "0.2.0").await;
        let pit_link = f
            .app
            .links()
            .get(&slotpilot_store::DeviceId::new("pit").unwrap())
            .unwrap();
        let _again = f.reconnect_on(&pit_link, "COM4", &pit);
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "done", "{status}");
        assert_eq!(status["uid"], "B0A7");
        assert_eq!(status["firmware_after"], "0.2.0");
        assert_eq!(start.lock().unwrap().firmware, "0.1.0");
        let kept = f.db.lock().unwrap().firmware_update().unwrap().unwrap();
        assert!(kept.contains("profile:pit"), "{kept}");
    }

    #[test]
    fn ports_are_the_same_through_links_and_com_ports_in_any_case() {
        assert!(same_port("COM3", "com3"));
        assert!(same_port(r"\\.\COM10", "COM10"));
        assert!(!same_port("COM3", "COM4"));
        assert!(!same_port("COM1", "COM10"));
        assert!(!same_port("Cö1", "COM1"), "no panic on other characters");
        assert!(same_port("/dev/tty.usbmodem1101", "/dev/cu.usbmodem1101"));
        assert!(!same_port("/dev/tty.usbmodem1101", "/dev/cu.usbmodem1102"));
        let folder = tempfile::tempdir().unwrap();
        let port = folder.path().join("ttyACM0");
        std::fs::write(&port, b"").unwrap();
        #[cfg(unix)]
        {
            let link = folder.path().join("usb-OSC_F00D-if00");
            std::os::unix::fs::symlink(&port, &link).unwrap();
            assert!(same_port(link.to_str().unwrap(), port.to_str().unwrap()));
        }
        assert!(!same_port("/dev/ttyACM0", "/dev/ttyACM1"));
    }

    #[tokio::test]
    async fn listing_devices_connects_to_none_also_while_the_service_connects() {
        let f = fixture();
        let other = crate::osrp_devices::tests::fake_device("5BA2");
        let own = crate::osrp_devices::tests::fake_device("F00D");
        {
            let mut ports = f.reach.ports.lock().unwrap();
            ports.insert("COM7".into(), other.clone());
            ports.insert("COM3".into(), own.clone());
        }
        f.reach.network.lock().unwrap().insert(
            "7C1F".into(),
            crate::osrp_devices::tests::fake_device("7C1F"),
        );
        f.reach.nearby.lock().unwrap().extend([
            crate::osrp_ble::BleDeviceDto {
                name: Some("OSRP Garage".into()),
                uid: Some("AB12".into()),
                board: None,
                firmware: None,
                reached: crate::osrp_ble::BleReached::Advertised,
            },
            crate::osrp_ble::BleDeviceDto {
                name: Some("OSRP Attic".into()),
                uid: None,
                board: None,
                firmware: None,
                reached: crate::osrp_ble::BleReached::Unidentified,
            },
        ]);
        let links = |found: &Value| -> Vec<String> {
            found
                .as_array()
                .unwrap()
                .iter()
                .map(|device| device["link"].as_str().unwrap().to_owned())
                .collect()
        };
        let all = ["serial:COM3", "serial:COM7", "tcp:7C1F", "ble:AB12"];
        let (_, found) = f
            .send(Some(&f.admin), Method::GET, "/api/controller/devices", None)
            .await;
        assert_eq!(links(&found), all, "the one without a uid cannot be opened");
        // The service connects to its device on COM3: the list is the same
        // after the track profile's device, which is not asked anything.
        f.app.link().want(
            crate::devices::stand_in(),
            crate::connector::Wanted::Hardware {
                device: Device::Osrp("COM3".into()),
                config: WiringConfig::new(Vec::new()),
                watchdog: None,
            },
        );
        let (_, found) = f
            .send(Some(&f.admin), Method::GET, "/api/controller/devices", None)
            .await;
        assert_eq!(links(&found)[0], "profile:simulator");
        assert_eq!(links(&found)[1..], all);
        assert_eq!(found[0]["held"], Value::Null);
        assert_eq!(found[1]["profile"], true);

        assert_eq!(f.reach.opened.load(Ordering::SeqCst), 0);
        for fake in [&other, &own] {
            assert!(fake.lock().unwrap().received.is_empty());
        }
    }

    #[tokio::test]
    async fn a_serial_port_without_an_osrp_device_says_so_once_opened() {
        let f = fixture();
        f.reach.silent_ports.lock().unwrap().insert("COM5".into());
        let (_, found) = f
            .send(Some(&f.admin), Method::GET, "/api/controller/devices", None)
            .await;
        assert_eq!(found[0]["link"], "serial:COM5");
        assert_eq!(found[0]["uid"], Value::Null);
        let (status, json) = f
            .send(
                Some(&f.admin),
                Method::GET,
                "/api/controller?device=serial:COM5",
                None,
            )
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("no_osrp_device"))
        );
    }

    #[tokio::test]
    async fn no_session_with_a_device_found_while_a_run_is_under_way() {
        let f = fixture();
        f.reach.ports.lock().unwrap().insert(
            "COM7".into(),
            crate::osrp_devices::tests::fake_device("5BA2"),
        );
        let staff = Some(Role::RaceControl);
        f.app
            .handle(r#"{"type":"select_kind","kind":"practice"}"#, staff)
            .unwrap();
        f.app.handle(r#"{"type":"start"}"#, staff).unwrap();
        let (status, json) = f
            .send(
                Some(&f.admin),
                Method::GET,
                "/api/controller?device=serial:COM7",
                None,
            )
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("not_in_setup"))
        );
        // Nor is any connected to to list it.
        let (_, found) = f
            .send(Some(&f.admin), Method::GET, "/api/controller/devices", None)
            .await;
        assert_eq!(found[0]["link"], "serial:COM7");
        assert_eq!(f.reach.opened.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn the_firmware_of_a_found_device_is_updated_and_kept_through_sessions_of_its_own() {
        let f = fixture();
        let other = crate::osrp_devices::tests::fake_device("5BA2");
        updatable(&mut other.lock().unwrap());
        f.reach
            .ports
            .lock()
            .unwrap()
            .insert("COM7".into(), other.clone());
        f.db.lock()
            .unwrap()
            .set_device_key("5BA2", &key1().to_hex(), 1)
            .unwrap();
        let (status, json) = f
            .send_bytes(
                "/api/controller/firmware?device=serial:COM7",
                versioned_image(),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{json}");
        // The device restarts with the image; a new session holds it on
        // trial until it keeps it.
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "done", "{status}");
        assert_eq!(status["uid"], "5BA2");
        assert_eq!(status["firmware_after"], "0.2.0");
        assert_eq!(other.lock().unwrap().firmware, "0.2.0");
        let kept = f.db.lock().unwrap().firmware_update().unwrap().unwrap();
        assert!(kept.contains("serial:COM7"), "{kept}");
    }

    fn key1() -> Key {
        Key::new(std::array::from_fn(|i| i as u8))
    }

    #[tokio::test]
    async fn administrators_set_a_new_key_over_usb_and_export_it() {
        let f = fixture();
        let (osrp, fake) = f.connect_device();
        let admin = Some(f.admin.as_str());
        // The device says it has no key yet.
        let (_, page) = f.send(admin, Method::GET, "/api/controller", None).await;
        assert_eq!(page["device"]["key_on_device"], false);
        let (status, _) = f
            .send(
                Some(&f.race_control),
                Method::POST,
                "/api/controller/key",
                Some(json!({})),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, json) = f
            .send(admin, Method::GET, "/api/controller/key", None)
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("no_device_key"))
        );
        let (status, _) = f
            .send(admin, Method::POST, "/api/controller/key", Some(json!({})))
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, json) = f
            .send(admin, Method::GET, "/api/controller/key", None)
            .await;
        let kept = Key::from_hex(json["key"].as_str().unwrap()).unwrap();
        assert_eq!(fake.lock().unwrap().key, Some(kept.clone()));
        let (_, page) = f.send(admin, Method::GET, "/api/controller", None).await;
        assert_eq!(page["device"]["key_stored"], true);
        assert_eq!(page["device"]["key_on_device"], true);
        // A new one is proved with the kept one.
        let (status, _) = f
            .send(
                admin,
                Method::POST,
                "/api/controller/key",
                Some(json!({"key": key1().to_hex()})),
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(fake.lock().unwrap().key, Some(key1()));
        // Never over TCP.
        osrp.controller.set_transport(Transport::Tcp);
        let (status, json) = f
            .send(admin, Method::POST, "/api/controller/key", Some(json!({})))
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("insecure_link"))
        );
        osrp.controller.set_transport(Transport::Serial);
        // Cleared with a proof, and forgotten.
        let (status, _) = f
            .send(admin, Method::DELETE, "/api/controller/key", None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(fake.lock().unwrap().key, None);
        let (status, _) = f
            .send(admin, Method::GET, "/api/controller/key", None)
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn a_key_the_device_has_is_entered_before_it_can_be_changed() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| fake.key = Some(key1()));
        let admin = Some(f.admin.as_str());
        let (status, json) = f
            .send(admin, Method::POST, "/api/controller/key", Some(json!({})))
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("device_has_key"))
        );
        let (status, json) = f
            .send(
                admin,
                Method::PUT,
                "/api/controller/key/stored",
                Some(json!({"key": "12"})),
            )
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::BAD_REQUEST, &json!("invalid_key"))
        );
        let (status, _) = f
            .send(
                admin,
                Method::PUT,
                "/api/controller/key/stored",
                Some(json!({"key": key1().to_hex().to_lowercase()})),
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, _) = f
            .send(admin, Method::POST, "/api/controller/key", Some(json!({})))
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_ne!(fake.lock().unwrap().key, Some(key1()));
        let (status, _) = f
            .send(admin, Method::DELETE, "/api/controller/key/stored", None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn protected_settings_are_changed_by_administrators_with_the_kept_key() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| fake.key = Some(key1()));
        let path = "/api/controller/settings";
        let change = Some(json!({"changes": {"radios": "ble"}}));
        // Known after the page read them.
        f.send(Some(&f.admin), Method::GET, "/api/controller", None)
            .await;
        let (status, _) = f
            .send(Some(&f.race_control), Method::PUT, path, change.clone())
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, json) = f
            .send(Some(&f.admin), Method::PUT, path, change.clone())
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("setting_protected"))
        );
        f.keep_key(&key1());
        let (status, json) = f.send(Some(&f.admin), Method::PUT, path, change).await;
        assert_eq!((status, json), (StatusCode::OK, json!({"restart": true})));
        assert!(fake.lock().unwrap().settings[0].contains(&"value=ble".to_owned()));
    }

    #[tokio::test]
    async fn the_firmware_is_checked_updated_and_followed() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| {
            fake.caps.push("update max=4096".into());
            fake.key = Some(key1());
        });
        let image: Vec<u8> = "OSRP test image, version 0.2.0. "
            .bytes()
            .cycle()
            .take(300)
            .collect();
        let (status, check) = f
            .send_bytes("/api/controller/firmware/check", image.clone())
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(check["fits"], true);
        assert_eq!(check["max"], 4096);
        assert_eq!(check["firmware"], "0.1.0");
        let (status, json) = f
            .send_bytes("/api/controller/firmware?version=0.2.0", image.clone())
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("no_device_key"))
        );
        f.keep_key(&key1());
        let (status, _) = f
            .send_bytes("/api/controller/firmware?version=0.2.0", image)
            .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        // The device restarts; the service connects to it again.
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while fake.lock().unwrap().firmware != "0.2.0" {
            assert!(std::time::Instant::now() < deadline, "not applied");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let _again = f.reconnect(&fake);
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "done", "{status}");
        assert_eq!(status["firmware_before"], "0.1.0");
        assert_eq!(status["firmware_after"], "0.2.0");
        assert_eq!(status["sent"], 300);
        // Kept, so a restart of the service shows it again.
        let kept = f.db.lock().unwrap().firmware_update().unwrap().unwrap();
        let kept: Value = serde_json::from_str(&kept).unwrap();
        assert_eq!(kept["status"], status);
        assert_eq!(kept["phase"], "over");
        let schema = |name: &str| json!({"$ref": format!("#/components/schemas/{name}")});
        assert_matches(schema("FirmwareUpdate"), &status);
        assert_matches(schema("FirmwareCheck"), &check);
    }

    #[tokio::test]
    async fn a_device_without_a_bootloader_or_update_says_so() {
        let f = fixture();
        let (_osrp, _fake) = f.connect_device();
        let admin = Some(f.admin.as_str());
        let (status, json) = f
            .send(admin, Method::POST, "/api/controller/bootloader", None)
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("unsupported"))
        );
        let (status, json) = f
            .send_bytes("/api/controller/firmware/check", vec![1, 2, 3])
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("unsupported"))
        );
        let (_, page) = f.send(admin, Method::GET, "/api/controller", None).await;
        assert_eq!(page["device"]["update_max"], Value::Null);
        assert_eq!(page["device"]["bootloader"], false);
    }

    /// A fake device that can be updated, with `key1` set.
    fn updatable(fake: &mut FakeState) {
        fake.caps.push("update max=4096".into());
        fake.key = Some(key1());
    }

    fn test_image() -> Vec<u8> {
        "OSRP test image, version 0.2.0. "
            .bytes()
            .cycle()
            .take(300)
            .collect()
    }

    /// The update once it is no longer running.
    async fn update_ended(f: &Fixture) -> Value {
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        loop {
            let (_, status) = f
                .send(
                    Some(&f.admin),
                    Method::GET,
                    "/api/controller/firmware",
                    None,
                )
                .await;
            if status["state"] != "running" && status["state"] != "confirming" {
                return status;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "still running: {status}"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Waits until `check` holds for the fake device.
    async fn until_fake(fake: &Arc<Mutex<FakeState>>, check: impl Fn(&FakeState) -> bool) {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !check(&fake.lock().unwrap()) {
            assert!(
                std::time::Instant::now() < deadline,
                "the device never got there"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// An ESP-IDF image of the version `0.2.0`.
    fn versioned_image() -> Vec<u8> {
        let mut image = crate::firmware::tests::esp_image(9, "0.2.0", "osc");
        image.resize(600, 0x5A);
        image
    }

    /// Waits until the update stands as `state`.
    async fn update_in(f: &Fixture, state: &str) -> Value {
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        loop {
            let (_, status) = f
                .send(
                    Some(&f.admin),
                    Method::GET,
                    "/api/controller/firmware",
                    None,
                )
                .await;
            if status["state"] == state {
                return status;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "never {state}: {status}"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    #[tokio::test]
    async fn an_image_that_does_not_start_is_rolled_back_and_said_so() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| {
            updatable(fake);
            fake.roll_back = true;
        });
        f.keep_key(&key1());
        let (status, _) = f
            .send_bytes("/api/controller/firmware", versioned_image())
            .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        until_fake(&fake, |fake| fake.boot != "B007").await;
        let _again = f.reconnect(&fake);
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "failed", "{status}");
        assert_eq!(status["error"], "rolled_back");
        assert_eq!(status["firmware_after"], "0.1.0");
    }

    #[tokio::test]
    async fn a_new_firmware_counts_only_once_kept_and_nothing_starts_meanwhile() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| {
            updatable(fake);
            fake.keep_after = None;
        });
        f.keep_key(&key1());
        f.send_bytes("/api/controller/firmware", versioned_image())
            .await;
        until_fake(&fake, |fake| fake.firmware == "0.2.0").await;
        let _again = f.reconnect(&fake);
        update_in(&f, "confirming").await;
        let staff = Some(Role::RaceControl);
        f.app
            .handle(r#"{"type":"select_kind","kind":"practice"}"#, staff)
            .unwrap();
        assert_eq!(
            f.app.handle(r#"{"type":"start"}"#, staff),
            Err(crate::protocol::ErrorCode::UpdateRunning)
        );
        // It crashes on trial: back on the old firmware.
        fake.lock().unwrap().crash();
        let _after = f.reconnect(&fake);
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "failed", "{status}");
        assert_eq!(status["error"], "rolled_back");
        assert_eq!(status["firmware_after"], "0.1.0");
        assert_eq!(f.app.handle(r#"{"type":"start"}"#, staff), Ok(()));
    }

    #[tokio::test]
    async fn a_device_that_does_not_keep_the_firmware_is_reported_after_a_good_session() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| {
            updatable(fake);
            // It breaks the rule of section 8: it never keeps one.
            fake.keep_after = None;
        });
        f.keep_key(&key1());
        f.send_bytes("/api/controller/firmware", versioned_image())
            .await;
        until_fake(&fake, |fake| fake.firmware == "0.2.0").await;
        let again = f.reconnect_resuming(&fake);
        update_in(&f, "confirming").await;
        tokio::time::sleep(Duration::from_millis(1_000)).await;
        // The cable is pulled for a moment: the connection goes on, and the
        // time of a good session begins again.
        fake.lock().unwrap().cut();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while again.controller.resumes() == 0 {
            assert!(std::time::Instant::now() < deadline, "not resumed");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let resumed = std::time::Instant::now();
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "failed", "{status}");
        assert_eq!(status["error"], "not_kept");
        assert!(
            resumed.elapsed() >= Duration::from_millis(1_300),
            "gave up {:?} after the break",
            resumed.elapsed()
        );
        // On trial still: no other update is taken.
        let (_, page) = f
            .send(Some(&f.admin), Method::GET, "/api/controller", None)
            .await;
        assert_eq!(page["device"]["trial"], true);
        let (status, json) = f
            .send_bytes("/api/controller/firmware", versioned_image())
            .await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("firmware_on_trial"))
        );
    }

    #[tokio::test]
    async fn a_device_that_kept_the_firmware_at_once_is_done_at_once() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(updatable);
        f.keep_key(&key1());
        f.send_bytes("/api/controller/firmware", versioned_image())
            .await;
        until_fake(&fake, |fake| fake.firmware == "0.2.0").await;
        fake.lock().unwrap().keep();
        let _again = f.reconnect(&fake);
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "done", "{status}");
        assert_eq!(status["firmware_after"], "0.2.0");
    }

    /// An update kept in the database as `phase`, of the device `F00D`
    /// from 0.1.0 to 0.2.0.
    fn kept_update(state: &str, phase: &str) -> String {
        json!({
            "status": {
                "state": state, "uid": "F00D", "sent": 300, "total": 300,
                "attempt": 1, "firmware_before": "0.1.0", "version": "0.2.0",
                "firmware_after": null, "error": null, "warning": null, "detail": null,
            },
            "phase": phase,
            "boot": "B007",
            "versions": {"image": "0.2.0", "named": null},
        })
        .to_string()
    }

    #[tokio::test]
    async fn an_update_cut_off_by_a_restart_while_sending_is_shown_as_interrupted() {
        let f = fixture_with(|db| {
            db.set_firmware_update(&kept_update("running", "sending"))
                .unwrap();
        });
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "failed", "{status}");
        assert_eq!(status["error"], "interrupted");
        assert!(
            !f.app
                .firmware_updating()
                .load(std::sync::atomic::Ordering::SeqCst)
        );
        let kept = f.db.lock().unwrap().firmware_update().unwrap().unwrap();
        assert!(kept.contains("interrupted"), "{kept}");
    }

    #[tokio::test]
    async fn an_update_on_trial_goes_on_after_a_restart_of_the_service() {
        // The device took the image (its start on trial is B007) and the
        // service restarted.
        let f = fixture_with(|db| {
            db.set_firmware_update(&kept_update("confirming", "trial"))
                .unwrap();
        });
        let staff = Some(Role::RaceControl);
        f.app
            .handle(r#"{"type":"select_kind","kind":"practice"}"#, staff)
            .unwrap();
        // Nothing starts until the device kept the image.
        assert_eq!(
            f.app.handle(r#"{"type":"start"}"#, staff),
            Err(crate::protocol::ErrorCode::UpdateRunning)
        );
        let (_osrp, _fake) = f.connect_with(|fake| fake.firmware = "0.2.0".into());
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "done", "{status}");
        assert_eq!(status["firmware_after"], "0.2.0");
        assert_eq!(f.app.handle(r#"{"type":"start"}"#, staff), Ok(()));
    }

    #[tokio::test]
    async fn the_phase_applying_is_kept_before_apply_goes_out() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(updatable);
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let updates = FirmwareUpdates::new(
            Arc::new(std::sync::atomic::AtomicBool::new(false)),
            db.clone(),
        );
        // The guard is asked right before each command goes out; the last
        // one is APPLY's.
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let (guard_db, guard_seen) = (db.clone(), seen.clone());
        let job = UpdateJob {
            image: test_image(),
            image_version: None,
            named_version: Some("0.2.0".into()),
            keys: vec![key1()],
            key_found: Box::new(|_| {}),
            guard: Arc::new(move || {
                let kept = guard_db.lock().unwrap().firmware_update().unwrap();
                let phase = kept
                    .and_then(|kept| serde_json::from_str::<Value>(&kept).ok())
                    .map(|kept| kept["phase"].as_str().unwrap_or("").to_owned())
                    .unwrap_or_default();
                guard_seen.lock().unwrap().push(phase);
                true
            }),
        };
        let device = f.app.link().osrp().unwrap();
        assert!(updates.start(link_source(f.app.link().clone()), None, device, job));
        until_fake(&fake, |fake| fake.firmware == "0.2.0").await;
        let seen = seen.lock().unwrap();
        assert_eq!(
            seen.last().map(String::as_str),
            Some("applying"),
            "{seen:?}"
        );
        assert!(
            seen[..seen.len() - 1]
                .iter()
                .all(|phase| phase == "sending")
        );
    }

    #[tokio::test]
    async fn an_update_cut_off_while_applying_goes_on_if_the_device_took_the_image() {
        // APPLY was about to go out when the service stopped; the device
        // came back on another start, with the image.
        let f = fixture_with(|db| {
            db.set_firmware_update(&kept_update("running", "applying"))
                .unwrap();
        });
        let (_osrp, _fake) = f.connect_with(|fake| {
            fake.boot = "B008".into();
            fake.firmware = "0.2.0".into();
        });
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "done", "{status}");
        // Still on the same start: APPLY never went out.
        let f = fixture_with(|db| {
            db.set_firmware_update(&kept_update("running", "applying"))
                .unwrap();
        });
        let (_osrp, _fake) = f.connect_device();
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "failed", "{status}");
        assert_eq!(status["error"], "interrupted");
    }

    #[tokio::test]
    async fn a_device_back_on_the_old_firmware_after_a_restart_rolled_back() {
        let f = fixture_with(|db| {
            db.set_firmware_update(&kept_update("running", "applied"))
                .unwrap();
        });
        // Another start, on the firmware before.
        let (_osrp, _fake) = f.connect_with(|fake| fake.boot = "B008".into());
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "failed", "{status}");
        assert_eq!(status["error"], "rolled_back");
    }

    #[tokio::test]
    async fn a_version_from_the_file_name_alone_never_makes_a_rollback() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| {
            updatable(fake);
            fake.image_firmware = Some("0.2.0-pico".into());
        });
        f.keep_key(&key1());
        // No version in the image; the name says another than it is.
        f.send_bytes("/api/controller/firmware?version=9.9.9", test_image())
            .await;
        until_fake(&fake, |fake| fake.firmware != "0.1.0").await;
        let _again = f.reconnect(&fake);
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "done", "{status}");
        assert_eq!(status["warning"], "other_version");
    }

    #[tokio::test]
    async fn an_apply_whose_answer_is_lost_is_not_flashed_again() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| {
            updatable(fake);
            fake.lose_apply_answer = true;
        });
        f.keep_key(&key1());
        f.send_bytes("/api/controller/firmware?version=0.2.0", test_image())
            .await;
        until_fake(&fake, |fake| fake.firmware == "0.2.0").await;
        let _again = f.reconnect(&fake);
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "done", "{status}");
        assert_eq!(status["attempt"], 1);
        assert_eq!(
            fake.lock().unwrap().received_starting("UPDATE BEGIN").len(),
            1
        );
    }

    #[tokio::test]
    async fn a_broken_connection_begins_the_update_again_three_times_at_most() {
        for breaks in [1, 3] {
            let f = fixture();
            let (_osrp, fake) = f.connect_with(|fake| {
                updatable(fake);
                fake.cut_updates = breaks;
            });
            f.keep_key(&key1());
            f.send_bytes("/api/controller/firmware?version=0.2.0", test_image())
                .await;
            let mut kept = Vec::new();
            for cut in 1..=breaks {
                until_fake(&fake, move |fake| fake.cut_updates == breaks - cut).await;
                if cut < 3 {
                    // The cable back in: the service goes on with the
                    // session it kept.
                    kept.push(f.reconnect(&fake));
                }
            }
            if breaks == 1 {
                // The device restarts with the image: connected anew.
                until_fake(&fake, |fake| fake.firmware == "0.2.0").await;
                kept.push(f.reconnect(&fake));
            }
            let status = update_ended(&f).await;
            if breaks == 1 {
                assert_eq!(status["state"], "done", "{status}");
                assert_eq!(status["attempt"], 2);
            } else {
                assert_eq!(status["state"], "failed", "{status}");
                assert_eq!(status["attempt"], 3);
                assert_eq!(status["error"], "not_connected");
            }
        }
    }

    #[tokio::test]
    async fn nothing_starts_while_an_update_runs() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| {
            updatable(fake);
            fake.update_work = Duration::from_secs(2);
        });
        f.keep_key(&key1());
        f.send_bytes("/api/controller/firmware?version=0.2.0", test_image())
            .await;
        until_fake(&fake, |fake| {
            !fake.received_starting("UPDATE END").is_empty()
        })
        .await;
        let staff = Some(Role::RaceControl);
        f.app
            .handle(r#"{"type":"select_kind","kind":"practice"}"#, staff)
            .unwrap();
        assert_eq!(
            f.app.handle(r#"{"type":"start"}"#, staff),
            Err(crate::protocol::ErrorCode::UpdateRunning)
        );
    }

    #[tokio::test]
    async fn keys_whose_answers_were_lost_are_found_by_the_next_proof() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| fake.key = Some(key1()));
        f.keep_key(&key1());
        let admin = Some(f.admin.as_str());
        let mut sent: Vec<String> = Vec::new();
        let mut kept = Vec::new();
        // Twice the answer is lost: every key sent stays known.
        for _ in 0..2 {
            fake.lock().unwrap().lose_key_answer = true;
            let (status, _) = f
                .send(admin, Method::POST, "/api/controller/key", Some(json!({})))
                .await;
            assert!(
                status.is_client_error() || status.is_server_error(),
                "{status}"
            );
            let new = fake.lock().unwrap().key.clone().unwrap();
            assert!(new != key1() && !sent.contains(&new.to_hex()));
            sent.insert(0, new.to_hex());
            assert_eq!(
                f.db.lock().unwrap().pending_device_keys("F00D").unwrap(),
                sent
            );
            // The cable back in: the device answers again.
            {
                let mut fake = fake.lock().unwrap();
                fake.cut();
                fake.silent = false;
            }
            kept.push(f.reconnect(&fake));
        }
        // The next protected action finds the key the device has.
        let (status, _) = f
            .send(
                admin,
                Method::PUT,
                "/api/controller/settings",
                Some(json!({"changes": {"radios": "ble"}})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let db = f.db.lock().unwrap();
        assert_eq!(db.device_key("F00D").unwrap(), Some(sent[0].clone()));
        assert!(db.pending_device_keys("F00D").unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_image_marked_for_another_board_is_refused() {
        let f = fixture();
        let (_osrp, _fake) = f.connect_with(updatable);
        f.keep_key(&key1());
        let image = crate::firmware::tests::marked_image("pico2w", "0.4.0", 0);
        let (_, check) = f
            .send_bytes("/api/controller/firmware/check", image.clone())
            .await;
        assert_eq!(check["image"]["board"], "pico2w");
        assert_eq!(check["image"]["version"], "0.4.0");
        assert_eq!(check["board_matches"], false);
        let (status, json) = f.send_bytes("/api/controller/firmware", image).await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("wrong_board"))
        );
    }

    #[tokio::test]
    async fn a_due_image_for_the_cable_is_refused_as_an_update() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| {
            updatable(fake);
            fake.board = "arduino-due".into();
        });
        f.keep_key(&key1());
        let cable = crate::firmware::tests::marked_image("arduino-due", "0.4.0", 0x0008_0151);
        let (_, check) = f
            .send_bytes("/api/controller/firmware/check", cable.clone())
            .await;
        assert_eq!(check["board_matches"], true);
        assert_eq!(check["image"]["update_image"], false);
        let (status, json) = f.send_bytes("/api/controller/firmware", cable).await;
        assert_eq!(
            (status, &json["error"]),
            (StatusCode::CONFLICT, &json!("not_update_image"))
        );
        assert!(fake.lock().unwrap().received_starting("UPDATE").is_empty());
        let update = crate::firmware::tests::marked_image("arduino-due", "0.4.0", 0x151);
        let (_, check) = f.send_bytes("/api/controller/firmware/check", update).await;
        assert_eq!(check["image"]["update_image"], true);
    }

    #[tokio::test]
    async fn an_upload_needs_a_login_before_it_is_read() {
        let f = fixture();
        let (_osrp, _fake) = f.connect_with(updatable);
        let request =
            test_support::request(Method::POST, "/api/controller/firmware/check", Login::None)
                .header(header::CONTENT_TYPE, "application/octet-stream");
        let response = f
            .service
            .clone()
            .oneshot(request.body(Body::from(test_image())).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn an_update_stops_when_the_guard_says_no_more() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| {
            updatable(fake);
            fake.update_work = Duration::from_secs(2);
        });
        let allowed = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let guard_allows = allowed.clone();
        let updates = FirmwareUpdates::default();
        let job = UpdateJob {
            image: (0..4_000).map(|i| (i % 251) as u8).collect(),
            image_version: None,
            named_version: Some("0.2.0".into()),
            keys: vec![key1()],
            key_found: Box::new(|_| {}),
            guard: Arc::new(move || guard_allows.load(std::sync::atomic::Ordering::SeqCst)),
        };
        let device = f.app.link().osrp().unwrap();
        assert!(updates.start(link_source(f.app.link().clone()), None, device, job));
        // A run about to begin while the device checks the image: APPLY
        // must not go out.
        until_fake(&fake, |fake| {
            !fake.received_starting("UPDATE END").is_empty()
        })
        .await;
        allowed.store(false, std::sync::atomic::Ordering::SeqCst);
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while updates.running() {
            assert!(std::time::Instant::now() < deadline);
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let status = updates.status();
        assert_eq!(status.state, crate::firmware::UpdateState::Failed);
        assert_eq!(status.error.as_deref(), Some("not_in_setup"));
        let fake = fake.lock().unwrap();
        assert!(fake.received_starting("UPDATE APPLY").is_empty());
        assert_eq!(fake.firmware, "0.1.0");
    }

    #[tokio::test]
    async fn an_upload_that_breaks_off_is_no_image_too_large() {
        let f = fixture();
        let (_osrp, _fake) = f.connect_with(updatable);
        let parts: Vec<Result<Bytes, std::io::Error>> = vec![
            Ok(Bytes::from_static(b"OSRP test image")),
            Err(std::io::Error::other("the browser went away")),
        ];
        let request = test_support::request(
            Method::POST,
            "/api/controller/firmware/check",
            Some(f.admin.as_str()),
        )
        .header(header::CONTENT_TYPE, "application/octet-stream");
        let body = Body::from_stream(futures_util::stream::iter(parts));
        let response = f
            .service
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        // The permit is back: the next upload is taken.
        let (status, _) = f
            .send_bytes("/api/controller/firmware/check", b"OSRP".to_vec())
            .await;
        assert_eq!(status, StatusCode::OK);
    }
}
