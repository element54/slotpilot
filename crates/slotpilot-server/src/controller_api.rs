//! The JSON HTTP API under `/api/controller` for the page that shows the
//! OSRP devices of the chosen track profile (each through the service's
//! connection to it, `device=profile:<device id>`), and the other OSRP
//! devices found (each through a connection of its own, `device`): what it
//! is, its settings as it describes them, changing them, naming and
//! restarting the device, and firmware updates over a serial link.
//! Administrators only. Nothing changes while a run is under way or the
//! start lights count down.
//! `Api` in `ui/src/lib/api/client.ts` calls it (types in
//! `ui/src/lib/api/controllers.ts`).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use axum::Json;
use axum::body::Body;
use axum::body::Bytes;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use slotpilot_cc::Controller;
use slotpilot_cc_osrp::settings::{Kind, Setting};
use slotpilot_cc_osrp::{self as osrp, OsrpController, RequestError, SettingsError, Transport};
use slotpilot_store::{ControllerKind, OsrpTarget, Role};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::App;
use crate::auth::Auth;
use crate::connector::{Device, Link, same_port};
use crate::devices::DeviceId;
use crate::diag_api::UsbDeviceDto;
use crate::firmware::{
    FirmwareUpdates, ImageInfo, MAX_IMAGE_BYTES, UPDATE_TIMING, UpdateJob, UpdateStatus,
    fits_board, inspect,
};
use crate::openapi::NeedsLogin;
use crate::osrp_devices::{DeviceTarget, FoundDevices, ManageError, Managed, Reach};
use crate::protocol::DeviceState;

/// How long a serial port may stay taken after the service's own
/// connection to the device let go of it.
const PORT_WAIT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct ControllerState {
    pub auth: Auth,
    pub app: App,
    pub firmware: FirmwareUpdates,
    /// One firmware image taken in at a time.
    pub uploads: Arc<tokio::sync::Semaphore>,
    /// The devices found besides the track profile's, and the connection
    /// to manage one of them.
    pub found_devices: FoundDevices,
    /// How devices are reached, also for a connection of their own (a
    /// firmware update, a restart).
    pub reach: Arc<dyn Reach>,
}

impl ControllerState {
    /// The page's state; devices are found and reached through `reach`.
    pub fn new(auth: Auth, app: App, reach: Arc<dyn Reach>) -> ControllerState {
        let firmware = FirmwareUpdates::new(app.firmware_updating());
        let found_devices = FoundDevices::new(reach.clone());
        found_devices.set_rules(
            {
                let app = app.clone();
                Arc::new(move || app.waits_in_setup())
            },
            {
                let firmware = firmware.clone();
                Arc::new(move || firmware.running())
            },
            {
                let app = app.clone();
                Arc::new(move |target, uid| {
                    profile_device(&app, target).is_some() || profile_uid(&app, uid).is_some()
                })
            },
        );
        ControllerState {
            firmware,
            auth,
            app,
            uploads: Arc::new(tokio::sync::Semaphore::new(1)),
            found_devices,
            reach,
        }
    }
}

/// How a request names a device of the chosen track profile (`device`):
/// `profile:` and the device's id in the track profile.
const PROFILE_LINK: &str = "profile:";

/// The device id `link` names as a device of the track profile, if it is
/// such a link.
fn profile_id(link: &str) -> Option<DeviceId> {
    link.strip_prefix(PROFILE_LINK).and_then(DeviceId::new)
}

/// The link that names the track profile's device `id` in requests.
fn profile_link(id: &DeviceId) -> String {
    format!("{PROFILE_LINK}{id}")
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
    /// the device anything (no `SETTINGS`), e.g. for a list of devices. A
    /// device found is opened either way.
    #[serde(default)]
    brief: bool,
}

/// The device a request is about.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Choice {
    /// A device of the chosen track profile, by its id, through the
    /// service's connection to it.
    Profile(DeviceId),
    /// A device found, through a connection of its own.
    Found(DeviceTarget),
}

/// The device `device` names; the track profile's main device for none,
/// and a device of the track profile for a link that names one, so that
/// none of the race's devices is ever greeted on a second connection.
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
        .find(|(_, link)| is_linked_device(link, target))
}

/// The device of the chosen track profile whose uid is `uid`, with its
/// link.
fn profile_uid(app: &App, uid: &str) -> Option<(DeviceId, Link)> {
    app.links()
        .all()
        .into_iter()
        .find(|(_, link)| has_uid(link, uid))
}

/// Whether `target` is the device `link` connects: its port, or its uid
/// as the track profile names it or as the device connected says.
fn is_linked_device(link: &Link, target: &DeviceTarget) -> bool {
    match target {
        DeviceTarget::Serial(port) => link
            .wanted_device()
            .as_ref()
            .and_then(Device::port)
            .is_some_and(|wanted| same_port(wanted, port)),
        DeviceTarget::Tcp(OsrpTarget::Uid(uid)) | DeviceTarget::Ble(uid) => has_uid(link, uid),
        DeviceTarget::Tcp(address @ OsrpTarget::Address { .. }) => link
            .wanted_device()
            .as_ref()
            .and_then(Device::address)
            .is_some_and(|wanted| wanted.eq_ignore_ascii_case(&address.to_string())),
    }
}

/// Whether `choice` is the device of the last firmware update: by its uid
/// while it is connected, else, as during the update, by how the request
/// that began it named it.
fn is_updated(state: &ControllerState, choice: &Choice) -> bool {
    let Some((link, uid)) = state.firmware.device() else {
        return false;
    };
    let is_uid = |other: &str| other.eq_ignore_ascii_case(&uid);
    match choice {
        Choice::Profile(id) => state.app.links().get(id).is_some_and(|device| {
            device.osrp().map_or_else(
                || link == profile_link(id) || has_uid(&device, &uid),
                |osrp| is_uid(&osrp.hello().uid),
            )
        }),
        Choice::Found(target) => state
            .found_devices
            .current()
            .filter(|managed| managed.target == *target)
            .map_or_else(
                || {
                    target.uid().is_some_and(is_uid)
                        || match (target, DeviceTarget::parse(&link)) {
                            (DeviceTarget::Serial(a), Some(DeviceTarget::Serial(b))) => {
                                same_port(a, &b)
                            }
                            (target, other) => other.as_ref() == Some(target),
                        }
                },
                |managed| is_uid(&managed.controller.hello().uid),
            ),
    }
}

/// Whether `uid` is the uid of the device `link` connects: as the track
/// profile names it, or as the device connected says.
fn has_uid(link: &Link, uid: &str) -> bool {
    let named = link
        .wanted_device()
        .as_ref()
        .and_then(Device::uid)
        .is_some_and(|wanted| wanted.eq_ignore_ascii_case(uid));
    let connected = link
        .osrp()
        .is_some_and(|osrp| osrp.hello().uid.eq_ignore_ascii_case(uid));
    named || connected
}

/// How the track profile's device `link` is reached, for a connection of
/// its own; `None` for a device that is no OSRP device.
fn profile_target(link: &Link) -> Option<DeviceTarget> {
    match link.wanted_device()? {
        Device::Osrp(port) => Some(DeviceTarget::Serial(port)),
        Device::OsrpTcp(target) => Some(DeviceTarget::Tcp(target)),
        Device::OsrpBle(uid) => Some(DeviceTarget::Ble(uid)),
        _ => None,
    }
}

/// What opening a connection to the device found `target` came to.
fn open_error(target: &DeviceTarget, error: osrp::OpenError) -> ApiError {
    match error {
        osrp::OpenError::OldFirmware => ApiError::Code(ErrorCode::OldFirmware),
        error if no_osrp_device(target, &error) => ApiError::Code(ErrorCode::NoOsrpDevice),
        error => {
            tracing::warn!("cannot connect to the OSRP device: {error}");
            ApiError::Code(ErrorCode::NotConnected)
        }
    }
}

/// Whether `error` says that nothing speaking OSRP is on the serial port
/// `target` names: a port lists no device before it is opened.
fn no_osrp_device(target: &DeviceTarget, error: &osrp::OpenError) -> bool {
    matches!(target, DeviceTarget::Serial(_))
        && matches!(
            error,
            osrp::OpenError::NoAnswer | osrp::OpenError::Malformed(_)
        )
}

/// The kind of controller a device found is, by how it is reached.
fn found_kind(target: &DeviceTarget) -> ControllerKind {
    match target {
        DeviceTarget::Serial(_) => ControllerKind::OsrpSerial,
        DeviceTarget::Tcp(_) => ControllerKind::OsrpTcp,
        DeviceTarget::Ble(_) => ControllerKind::OsrpBle,
    }
}

/// Opens `target` to manage it, trying again for a while as long as its
/// serial port is still taken (e.g. by the service's own connection that
/// just let go of it).
fn open_apart(
    reach: &dyn Reach,
    target: &DeviceTarget,
    timing: osrp::Timing,
) -> Result<osrp::Osrp, osrp::OpenError> {
    let until = Instant::now() + PORT_WAIT;
    loop {
        match reach.manage(target, timing) {
            Ok((device, _)) => return Ok(device),
            Err(osrp::OpenError::Port(_) | osrp::OpenError::Io(_)) if Instant::now() < until => {
                thread::sleep(Duration::from_millis(100));
            }
            Err(error) => return Err(error),
        }
    }
}

/// Lets go of the track profile's device `link`: its connection is
/// suspended with `suspend` and ended (with `BYE`, so the race's configuration ends) until
/// [`Link::suspend`] gives it back.
fn let_go(link: &Link, suspend: impl FnOnce(&Link)) {
    let connected = link.osrp();
    suspend(link);
    if let Some(connected) = connected {
        connected.close();
    }
}

/// Runs `work` on a connection of its own to the track profile's device
/// `link`, with the race's connection ended meanwhile: e.g. `RESTART`,
/// which a device refuses while a configuration is in force.
fn apart<T>(
    state: &ControllerState,
    link: &Link,
    work: impl FnOnce(&OsrpController) -> Result<T, ApiError>,
) -> Result<T, ApiError> {
    let target = profile_target(link).ok_or(ApiError::Code(ErrorCode::NotConnected))?;
    let_go(link, |link| link.suspend(true));
    let result = open_apart(state.reach.as_ref(), &target, osrp::Timing::default())
        .map_err(|error| open_error(&target, error))
        .and_then(|device| {
            let done = work(&device.controller);
            device.controller.close();
            done
        });
    link.suspend(false);
    result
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
        .routes(routes!(check_firmware))
        .routes(routes!(update_firmware, firmware_status))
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
    /// How the connection to it stands: `updating` while a firmware update
    /// has the device, `testing` while a connector test has it.
    pub state: DeviceState,
    /// The OSRP device connected for the chosen track profile; `null` for
    /// another kind of controller or while none is connected.
    #[schema(required = true)]
    pub device: Option<OsrpDeviceDto>,
    /// Whether settings may change and the device may restart now: only in
    /// setup, never while a run is under way or the start lights count
    /// down.
    pub may_change: bool,
    /// The OSRP device the track profile names runs a firmware of an older
    /// OSRP, which SlotPilot no longer speaks: it has to be updated over
    /// USB with the firmware's own tool first.
    pub old_firmware: bool,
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
    /// Whether the firmware it runs was applied by an update and is on
    /// trial, not kept yet: a restart now brings back the firmware before.
    pub trial: bool,
    /// The id of the configuration in force when it was last greeted;
    /// `null` for none.
    #[schema(required = true)]
    pub cfg: Option<String>,
    /// That configuration is not SlotPilot's (e.g. another program's): it
    /// is left as it is, so the device refuses a restart and an update
    /// until it ends.
    pub foreign_cfg: bool,
    /// The configuration the device held when this connection first
    /// greeted it, if it was not this one's: another program's, or
    /// SlotPilot's for another wiring. The race's connection replaced it.
    #[schema(required = true)]
    pub found_cfg: Option<String>,
    /// Its capabilities, as it reports them.
    pub capabilities: Vec<CapabilityDto>,
    /// Its settings, in the order it shows them; empty without the
    /// capability `settings`.
    pub settings: Vec<SettingDto>,
    /// Why the settings could not be read, if so.
    #[schema(required = true)]
    pub settings_error: Option<String>,
    /// The largest firmware image it takes; `null` if it cannot be updated
    /// (capability `update`). Updates go only over a serial link (USB).
    #[schema(required = true)]
    pub update_max: Option<u64>,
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

/// Whether the configuration `cfg` is not SlotPilot's.
fn foreign(cfg: Option<&str>) -> bool {
    cfg.is_some_and(|cfg| !osrp::cfg::is_ours(cfg))
}

/// What the device says about itself. In setup its settings are read
/// afresh (`SETTINGS`); while a run is under way or the start lights count
/// down, nothing is asked, so that no command stands between the race and
/// its outputs, and the settings read last are shown.
fn device_of(
    osrp: &OsrpController,
    quiet: bool,
    port: Option<String>,
    address: Option<String>,
) -> OsrpDeviceDto {
    let hello = osrp.hello();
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
        name: hello.name.clone(),
        board: hello.board.clone(),
        firmware: hello.firmware.clone(),
        proto: format!("{}.{}", hello.proto.0, hello.proto.1),
        boot: hello.boot.clone(),
        transport: osrp.transport(),
        port,
        address,
        trial: hello.trial == Some(true),
        foreign_cfg: foreign(hello.cfg.as_deref()),
        cfg: hello.cfg.clone(),
        found_cfg: osrp.found_cfg(),
        capabilities: osrp
            .caps()
            .iter()
            .map(|cap| CapabilityDto {
                name: cap.name.clone(),
                fields: cap.fields.clone(),
            })
            .collect(),
        settings,
        settings_error,
        update_max: osrp
            .has("update")
            .then(|| osrp.update_max().map(|max| max as u64))
            .flatten(),
    }
}

/// The controller and its OSRP device
///
/// The kind of controller of a device of the chosen track profile (the
/// main one, or the one `device` names as `profile:<device id>`) and,
/// while an OSRP device is connected for it, what the device says about
/// itself, its capabilities and its settings (read afresh, unless
/// `brief`). Reading disturbs no race. With `device` naming a device
/// found, that device, opened on a connection of its own: this is where a
/// device listed is first connected to.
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
        (status = CONFLICT, description = "A device found (`device`) needs a connection of its \
            own: not while a run is under way (`not_in_setup`) or a firmware update runs \
            (`update_running`), not while it cannot be reached (`not_connected`), never the \
            track profile's device (`profile_device`); on a serial port, no OSRP device \
            answers (`no_osrp_device`); it runs a firmware of an older OSRP, to be updated \
            over USB first (`old_firmware`); a connector test has it (`device_in_test`)"),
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
                    state: status.state,
                    device: link.osrp().map(|osrp| {
                        device_of(
                            &osrp,
                            chosen.brief || !app.waits_in_setup(),
                            status.port.clone(),
                            status.address.clone(),
                        )
                    }),
                    may_change: app.waits_in_setup(),
                    old_firmware: link.old_firmware(),
                    chosen: None,
                    profile_device: Some(id),
                    profile_name: app.device_name(&id),
                }))
            }
            Choice::Found(target) => {
                let managed = found_to_change(state, &target)?;
                let osrp = &managed.controller;
                let port = match &target {
                    DeviceTarget::Serial(port) => Some(port.clone()),
                    _ => None,
                };
                Ok(Json(ControllerPageDto {
                    kind: found_kind(&target),
                    state: DeviceState::Connected,
                    device: Some(device_of(osrp, false, port, managed.address)),
                    may_change: app.waits_in_setup(),
                    old_firmware: false,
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
/// one this page manages are described from their connections.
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
    /// response), or what its connection says; `null` where not known. On
    /// a serial port nothing is known until the device is opened.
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
    /// It is a device the chosen track profile uses: managed as that,
    /// never through a connection of its own.
    pub profile: bool,
    /// This page manages it now, through a connection of its own.
    pub managed: bool,
    /// Its firmware is being updated, so it is not connected otherwise.
    pub updating: bool,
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
            profile: false,
            managed: false,
            updating: false,
            profile_device: None,
            profile_name: None,
        }
    }

    /// The track profile's device `id`, as it is known through its link.
    fn of_profile(app: &App, id: DeviceId, link: &Link, transport: Transport) -> FoundDeviceDto {
        let status = link.status();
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
            profile: true,
            managed: false,
            updating: status.state == DeviceState::Updating,
            profile_device: Some(id),
            profile_name: app.device_name(&id),
        };
        match link.osrp() {
            Some(osrp) => found.with_hello(&osrp.hello()),
            None => found,
        }
    }

    fn with_hello(mut self, hello: &osrp::Hello) -> FoundDeviceDto {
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
/// described from their connections.
fn find_devices(state: &ControllerState) -> Vec<FoundDeviceDto> {
    let app = &state.app;
    let reach = state.reach.as_ref();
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
            }
        } else if let Some(managed) = managed.as_ref().filter(|managed| managed.target == *target) {
            found = found.with_hello(&managed.controller.hello());
            found.managed = true;
            found.address = found.address.or(managed.address.clone());
        }
        found.updating =
            state.firmware.running() && is_updated(state, &Choice::Found(target.clone()));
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
/// from their connections (a device found that is one of the track
/// profile's is marked `profile`, never managed on its own). Each one's
/// `link` names it in the other requests of the controller page
/// (`device`), e.g. to set up a spare device; a device is connected to
/// only once it is opened.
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

/// Refuses a change while a run is under way, the start lights count down
/// or a firmware update runs.
fn may_change(state: &ControllerState) -> Result<(), ApiError> {
    if !state.app.waits_in_setup() {
        return Err(ApiError::Code(ErrorCode::NotInSetup));
    }
    if state.firmware.running() {
        return Err(ApiError::Code(ErrorCode::UpdateRunning));
    }
    Ok(())
}

/// A device a request works with. A device found is kept from a connector
/// test and the race's connection until the request is done.
struct Worked {
    osrp: Arc<OsrpController>,
    _found: Option<Managed>,
}

impl Worked {
    fn of_profile(osrp: Arc<OsrpController>) -> Worked {
        Worked { osrp, _found: None }
    }

    fn found(managed: Managed) -> Worked {
        Worked {
            osrp: managed.controller.clone(),
            _found: Some(managed),
        }
    }
}

impl std::ops::Deref for Worked {
    type Target = OsrpController;

    fn deref(&self) -> &OsrpController {
        &self.osrp
    }
}

/// The device a request is about, while nothing runs: no run, no
/// countdown, no firmware update. A device found gets a connection of its
/// own.
fn device_to_change(state: &ControllerState, choice: &Choice) -> Result<Worked, ApiError> {
    match choice {
        Choice::Profile(id) => {
            may_change(state)?;
            link_of(&state.app, id)?
                .osrp()
                .map(Worked::of_profile)
                .ok_or(ApiError::Code(ErrorCode::NotConnected))
        }
        Choice::Found(target) => found_to_change(state, target).map(Worked::found),
    }
}

/// The connection to the device found `target`, while nothing runs. A
/// serial port is first known to have an OSRP device here. A device that
/// turns out to be one of the track profile's is left at once, without
/// `BYE`, and refused: the race's connection takes it back.
fn found_to_change(state: &ControllerState, target: &DeviceTarget) -> Result<Managed, ApiError> {
    may_change(state)?;
    let open = state.found_devices.current();
    let managed = state
        .found_devices
        .open(target)
        .map_err(|error| match error {
            ManageError::InTest => ApiError::Code(ErrorCode::DeviceInTest),
            ManageError::Open(error) => open_error(target, error),
        })?;
    if open.is_none_or(|open| open.target != *target) {
        let port = match target {
            DeviceTarget::Serial(port) => Some(port.as_str()),
            DeviceTarget::Tcp(_) | DeviceTarget::Ble(_) => None,
        };
        state
            .app
            .remember_osrp_device(port, &managed.controller.info());
    }
    if profile_uid(&state.app, &managed.controller.hello().uid).is_some() {
        state.found_devices.close(target);
        return Err(ApiError::Code(ErrorCode::ProfileDevice));
    }
    Ok(managed)
}

/// The device a request is about, for what changes nothing on it: the
/// track profile's whatever runs; a device found only while nothing runs,
/// since it needs a connection of its own.
fn device_for(state: &ControllerState, choice: &Choice) -> Result<Worked, ApiError> {
    match choice {
        Choice::Profile(id) => link_of(&state.app, id)?
            .osrp()
            .map(Worked::of_profile)
            .ok_or(ApiError::Code(ErrorCode::NotConnected)),
        Choice::Found(_) => device_to_change(state, choice),
    }
}

/// Asked right before each command goes to the device: a run may have
/// begun since the request came.
fn in_setup(app: &App) -> osrp::Guard {
    let app = app.clone();
    Arc::new(move || app.waits_in_setup())
}

fn settings_error(error: SettingsError) -> ApiError {
    ApiError::Code(match error {
        SettingsError::Unsupported | SettingsError::Missing(_) => ErrorCode::Unsupported,
        SettingsError::NoSuchSetting(_) => ErrorCode::UnknownSetting,
        SettingsError::Value(..) => ErrorCode::InvalidSettingValue,
        SettingsError::NotSerial => ErrorCode::SerialOnly,
        SettingsError::ApplyUnanswered => ErrorCode::DeviceRefused,
        SettingsError::TooLarge { .. } => ErrorCode::ImageTooLarge,
        SettingsError::InvalidName => ErrorCode::InvalidDeviceName,
        SettingsError::Request(RequestError::Closed) => ErrorCode::NotConnected,
        SettingsError::Request(RequestError::NotNow) => ErrorCode::NotInSetup,
        // A configuration in force: another program's, since the race's
        // is ended first.
        SettingsError::Request(RequestError::Refused(code, _)) if code == "busy" => {
            ErrorCode::ForeignConfiguration
        }
        SettingsError::Request(e) => {
            tracing::warn!("OSRP device: {e}");
            ErrorCode::DeviceRefused
        }
    })
}

/// Change settings of the OSRP device
///
/// Changes them one after the other, each value checked against the
/// settings read afresh first; a refused one stops the rest and those
/// changed before it are set back. Secrets (e.g. a Wi-Fi password) go
/// over any connection. Only in setup.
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
            (`not_in_setup`), a firmware update runs (`update_running`), no OSRP device is \
            connected (`not_connected`), or it has no settings (`unsupported`). \
            For a device found (`device`): it is the track profile's device \
            (`profile_device`), or it runs a firmware of an older OSRP (`old_firmware`), or a \
            connector test has it (`device_in_test`)"),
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
/// The device starts anew, e.g. so that changed settings take effect. A
/// device of the track profile is first let go by the race's connection
/// (`BYE`, which ends its configuration, as the device refuses a restart
/// while one is in force) and restarted on a connection of its own; the
/// service then connects to it again. Only in setup.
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
            (`not_in_setup`), a firmware update runs (`update_running`), no OSRP device is \
            connected (`not_connected`), or it holds a configuration that is not SlotPilot's \
            (`foreign_configuration`). \
            For a device found (`device`): it is the track profile's device \
            (`profile_device`), or it runs a firmware of an older OSRP (`old_firmware`), or a \
            connector test has it (`device_in_test`)"),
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
        let guard = in_setup(&state.app);
        let uid = match choose(&state.app, chosen.device.as_deref())? {
            Choice::Profile(id) => {
                may_change(state)?;
                let link = link_of(&state.app, &id)?;
                if link.osrp().is_none() {
                    return Err(ApiError::Code(ErrorCode::NotConnected));
                }
                apart(state, &link, |osrp| {
                    // This connection does not go on with the device: it
                    // ends with the answer, so it neither comes back after
                    // the restart nor says `BYE` there.
                    osrp.restart_and_close(Some(guard))
                        .map_err(settings_error)?;
                    Ok(osrp.hello().uid)
                })?
            }
            choice @ Choice::Found(_) => {
                let osrp = device_to_change(state, &choice)?;
                osrp.restart(Some(guard)).map_err(settings_error)?;
                osrp.hello().uid
            }
        };
        tracing::info!("OSRP device {uid}: restarted on request");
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
/// The device stores the name (`NAME`) and advertises itself with it on
/// the network and over Bluetooth LE from then on. Hosts know a device by
/// its uid, never by its name, so track profiles stay as they are. Leading
/// and trailing spaces are dropped. Only in setup.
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
            For a device found (`device`): it is the track profile's device \
            (`profile_device`), or it runs a firmware of an older OSRP (`old_firmware`), or a \
            connector test has it (`device_in_test`)"),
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
            .map_err(|error| match error {
                SettingsError::Request(RequestError::Refused(code, _)) if code == "unsupported" => {
                    ApiError::Code(ErrorCode::Unsupported)
                }
                SettingsError::Request(RequestError::Refused(code, _))
                    if code == "too_long" || code == "bad_args" =>
                {
                    ApiError::Code(ErrorCode::InvalidDeviceName)
                }
                error => settings_error(error),
            })?;
        tracing::info!("OSRP device {}: named {name:?}", osrp.hello().uid);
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
    /// The SHA-256 of the image, lower-case hex.
    pub sha256: String,
}

/// How long an upload of an image may take.
const UPLOAD_TIME: Duration = Duration::from_secs(300);

/// The image of an upload, read only once an administrator is logged in
/// and no other image is being taken in (`update_running`), so that
/// nobody else can make the service hold large bodies.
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
/// version, project and chip, and whether it is a firmware of an older
/// OSRP) and whether it fits the connected device; nothing goes to the
/// device.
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
            cannot be updated (`unsupported`), or another upload runs (`update_running`). \
            For a device found (`device`): it is the track profile's device \
            (`profile_device`), or it runs a firmware of an older OSRP (`old_firmware`), or a \
            connector test has it (`device_in_test`)"),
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
        sha256: Sha256::digest(image)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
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
/// Begins updating the device with the image, only over a serial link
/// (USB): the service lets go of the device (a device of the track
/// profile is let go by the race's connection, which comes back once the
/// update is over), opens a connection of its own to it and sends
/// `UPDATE BEGIN` with the image's SHA-256, the image in blocks, `END`
/// and `APPLY`. The device restarts with it on trial; the service keeps
/// the connection until the device keeps it (`KEPT`, a little over a
/// minute later). If the connection breaks while the image is sent, the
/// update begins again. `GET` follows it. Only in setup; each command
/// checks that again.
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
            (`not_in_setup`), an update or another upload runs (`update_running`), no OSRP \
            device is connected (`not_connected`), it cannot be updated (`unsupported`), \
            only over a serial link (`serial_only`), the image mark names another board \
            (`wrong_board`), the image is a firmware of an older OSRP (`old_osrp_image`), \
            the firmware it runs is still on trial (`firmware_on_trial`), the device holds \
            a configuration that is not SlotPilot's (`foreign_configuration`), or the image \
            cannot be sent as an update, as an Arduino Due image linked to be flashed by \
            cable (`not_update_image`). \
            For a device found (`device`): it is the track profile's device \
            (`profile_device`), or it runs a firmware of an older OSRP (`old_firmware`), or a \
            connector test has it (`device_in_test`)"),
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
        if !osrp.has("update") {
            return Err(ApiError::Code(ErrorCode::Unsupported));
        }
        if osrp.transport() != Some(Transport::Serial) {
            return Err(ApiError::Code(ErrorCode::SerialOnly));
        }
        let checked = check(&osrp, &body)?;
        if !checked.fits {
            return Err(ApiError::Code(ErrorCode::ImageTooLarge));
        }
        if checked.image.old_osrp {
            return Err(ApiError::Code(ErrorCode::OldOsrpImage));
        }
        // An image whose image mark names another board is refused; one
        // of another chip only warned of.
        if checked.image.board.is_some() && checked.board_matches == Some(false) {
            return Err(ApiError::Code(ErrorCode::WrongBoard));
        }
        if checked.image.update_image == Some(false) {
            return Err(ApiError::Code(ErrorCode::NotUpdateImage));
        }
        let before = osrp.hello();
        // A firmware still on trial takes no update (section 8).
        if before.trial == Some(true) {
            return Err(ApiError::Code(ErrorCode::FirmwareOnTrial));
        }
        // Nor does a device with another program's configuration in
        // force, which is left as it is.
        if matches!(choice, Choice::Found(_)) && before.cfg.is_some() {
            return Err(ApiError::Code(ErrorCode::ForeignConfiguration));
        }
        // The device's connection is let go of only once the update counts
        // as running, so that every page can say why it is gone.
        type Once = Box<dyn FnOnce() + Send>;
        let (link, target, release, finish): (String, DeviceTarget, Once, Once) = match &choice {
            Choice::Profile(id) => {
                let link = link_of(&state.app, id)?;
                let target =
                    profile_target(&link).ok_or(ApiError::Code(ErrorCode::NotConnected))?;
                let again = link.clone();
                (
                    profile_link(id),
                    target,
                    Box::new(move || let_go(&link, Link::suspend_for_update)),
                    Box::new(move || again.suspend(false)),
                )
            }
            Choice::Found(target) => {
                let (found, own) = (state.found_devices.clone(), target.clone());
                (
                    target.link(),
                    target.clone(),
                    Box::new(move || found.close(&own)),
                    Box::new(|| {}),
                )
            }
        };
        let reach = state.reach.clone();
        let job = UpdateJob {
            link,
            image: body.to_vec(),
            image_version: checked.image.version,
            named_version: query.version,
            open: Box::new(move || {
                release();
                open_apart(reach.as_ref(), &target, UPDATE_TIMING)
            }),
            finish,
            guard: in_setup(&state.app),
        };
        if !state.firmware.start(&before, job) {
            return Err(ApiError::Code(ErrorCode::UpdateRunning));
        }
        Ok(StatusCode::ACCEPTED)
    })
    .await
}

/// How the firmware update stands
///
/// The last update since the service started, of whichever device
/// (`this_device`: of the one `device` names): running with its progress,
/// restarting, on trial until the device keeps the new firmware, done with the
/// firmware the device reports now, or failed and why.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/controller/firmware",
    tag = "controller",
    operation_id = "getControllerFirmwareUpdate",
    extensions(("x-stability" = json!("experimental"))),
    params(Chosen),
    responses(
        (status = OK, description = "The update", body = UpdateStatus),
        (status = BAD_REQUEST, description = "Not a device's link (`bad_request`)"),
        NeedsLogin,
    )
)]
async fn firmware_status(
    State(state): State<ControllerState>,
    Query(chosen): Query<Chosen>,
    headers: HeaderMap,
) -> ApiResult<Json<UpdateStatus>> {
    with_role(&state, &headers, Role::Admin, move |state, _| {
        let choice = choose(&state.app, chosen.device.as_deref())?;
        Ok(Json(UpdateStatus {
            this_device: is_updated(state, &choice),
            ..state.firmware.status()
        }))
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
    use slotpilot_cc_wiring::{Input, LaneConfig, Level, WiringConfig};
    use slotpilot_store::Database;
    use tempfile::TempDir;
    use tower::ServiceExt;

    use super::*;
    use crate::app::tests::app;
    use crate::connector::Device;
    use crate::openapi::assert_matches;
    use crate::test_support::{self, Login};

    struct Fixture {
        /// The devices found, on fake ports and a fake network.
        reach: Arc<crate::osrp_devices::tests::FakeReach>,
        service: Router,
        found: FoundDevices,
        updates: FirmwareUpdates,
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
        let reach = Arc::new(crate::osrp_devices::tests::FakeReach::default());
        let state = ControllerState::new(auth, app.clone(), reach.clone());
        Fixture {
            reach,
            found: state.found_devices.clone(),
            updates: state.firmware.clone(),
            service: router(state).split_for_parts().0,
            app,
            admin,
            race_control,
            _folder: folder,
        }
    }

    /// The wiring the fake devices are configured with.
    fn one_lane() -> WiringConfig {
        WiringConfig::new(vec![LaneConfig::new(
            Input {
                number: 1,
                active: Level::Low,
            },
            None,
        )])
    }

    /// The settings of the fake devices, as `SETTINGS` gives them.
    fn settings() -> Vec<Vec<String>> {
        [
            vec![
                "radios",
                "set",
                "values=wifi,ble",
                "value=wifi,ble",
                "restart=1",
            ],
            vec![
                "brightness",
                "int",
                "min=0",
                "max=100",
                "step=10",
                "unit=%",
                "value=60",
            ],
            vec!["colour", "rgb", "value=FF0000"],
        ]
        .into_iter()
        .zip(["Radios", "LED brightness", "Colour"])
        .map(|(words, label)| {
            words
                .into_iter()
                .map(str::to_owned)
                .chain([format!("label={label}")])
                .collect()
        })
        .collect()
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

        /// Connects a fake OSRP device with settings on a serial port, as
        /// the race's connection does.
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

        /// As `connect_with`, on `link` at the serial port `port`, where
        /// a connection of its own also reaches the device.
        fn connect_on(
            &self,
            link: &crate::connector::Link,
            port: &str,
            change: impl FnOnce(&mut FakeState),
        ) -> (slotpilot_cc_osrp::Osrp, Arc<Mutex<FakeState>>) {
            let (device, fake) = FakeDevice::new();
            {
                let mut fake = fake.lock().unwrap();
                fake.caps.push("settings".into());
                fake.settings = settings();
                change(&mut fake);
            }
            self.reach
                .ports
                .lock()
                .unwrap()
                .insert(port.into(), fake.clone());
            let options = slotpilot_cc_osrp::Options::default().over(Transport::Serial);
            let osrp = slotpilot_cc_osrp::start(device, one_lane(), options).unwrap();
            link.connect_osrp(Device::Osrp(port.into()), osrp.controller.clone());
            (osrp, fake)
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
                "state": "connected",
                "device": null,
                "may_change": true,
                "old_firmware": false,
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
        assert_eq!(
            (&device["foreign_cfg"], &device["found_cfg"]),
            (&json!(false), &Value::Null)
        );
        assert_eq!(
            device["capabilities"],
            json!([{"name": "io", "fields": []}, {"name": "settings", "fields": []}])
        );
        let settings = device["settings"].as_array().unwrap();
        assert_eq!(settings.len(), 3);
        assert_eq!(settings[0]["type"], "set");
        assert_eq!(settings[0]["restart"], true);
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
        let (status, json) = f
            .send(token, Method::PUT, path, change("radios", "ble"))
            .await;
        assert_eq!((status, json), (StatusCode::OK, json!({"restart": true})));
        for (key, value, status, code) in [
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
            assert_eq!(
                (got, &test_support::code_of(&json)),
                (status, &json!(code)),
                "{key}"
            );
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
            (status, &test_support::code_of(&json)),
            (StatusCode::CONFLICT, &json!("not_in_setup"))
        );
        let (status, _) = f
            .send(token, Method::POST, "/api/controller/restart", None)
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        let (_, page) = f.send(token, Method::GET, "/api/controller", None).await;
        assert_eq!(page["may_change"], false);
        assert_eq!(page["device"]["uid"], "F00D");
        // Nothing is asked of the device while the run is under way.
        let fake = fake.lock().unwrap();
        assert!(fake.received_starting("SETTINGS").is_empty());
        assert!(fake.received_starting("BYE").is_empty());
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

    #[tokio::test]
    async fn only_administrators_restart_the_device_and_only_in_setup() {
        let f = fixture();
        let path = "/api/controller/restart";
        let (status, json) = f.send(Some(&f.admin), Method::POST, path, None).await;
        assert_eq!(
            (status, &test_support::code_of(&json)),
            (StatusCode::CONFLICT, &json!("not_connected"))
        );
        let (_osrp, fake) = f.connect_device();
        let (status, _) = f
            .send(Some(&f.race_control), Method::POST, path, None)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let boot = fake.lock().unwrap().boot.clone();
        let (status, json) = f.send(Some(&f.admin), Method::POST, path, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{json}");
        until_fake(&fake, |fake| fake.boot != boot).await;
        // The race's configuration ended first, as the device refuses a
        // restart while one is in force; the race's connection comes back.
        // The connection of its own ends with the restart: nothing more
        // reaches the device on it, so no `BYE` after the restart.
        let fake = fake.lock().unwrap();
        assert_eq!(fake.received_starting("BYE").len(), 1);
        assert_eq!(fake.received.last().map(String::as_str), Some("RESTART"));
        assert_eq!(fake.connections, 2, "the race's and the restart's");
        drop(fake);
        assert_ne!(
            f.app.link().status().state,
            crate::protocol::DeviceState::Testing
        );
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
            (status, &test_support::code_of(&json)),
            (StatusCode::CONFLICT, &json!("not_connected"))
        );
        // A device that stores no name takes none, and one may refuse a
        // name the service would let pass.
        for (refusal, status, code) in [
            ("unsupported", StatusCode::CONFLICT, "unsupported"),
            ("too_long", StatusCode::BAD_REQUEST, "invalid_device_name"),
            ("bad_args", StatusCode::BAD_REQUEST, "invalid_device_name"),
            ("storage", StatusCode::BAD_GATEWAY, "device_refused"),
        ] {
            let (osrp, _) = f.connect_with(|fake| fake.refuse_name = Some(refusal.into()));
            let (answered, json) = f
                .send(Some(&f.admin), Method::PUT, path, body("Bahn"))
                .await;
            assert_eq!(
                (answered, &test_support::code_of(&json)),
                (status, &json!(code)),
                "{refusal}"
            );
            drop(osrp);
        }
        let (_osrp, fake) = f.connect_device();
        let (status, _) = f
            .send(Some(&f.race_control), Method::PUT, path, body("Bahn"))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, json) = f
            .send(Some(&f.admin), Method::PUT, path, body("a\"b"))
            .await;
        assert_eq!(
            (status, &test_support::code_of(&json)),
            (StatusCode::BAD_REQUEST, &json!("invalid_device_name"))
        );
        let (status, _) = f
            .send(Some(&f.admin), Method::PUT, path, body("  Keller Bahn "))
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(fake.lock().unwrap().name, "Keller Bahn");
        let (_, page) = f
            .send(Some(&f.admin), Method::GET, "/api/controller", None)
            .await;
        assert_eq!(page["device"]["name"], "Keller Bahn");
    }

    #[tokio::test]
    async fn the_page_says_when_the_device_runs_a_firmware_of_an_older_osrp() {
        let f = fixture();
        f.app.link().old_firmware_found();
        let (_, page) = f
            .send(Some(&f.admin), Method::GET, "/api/controller", None)
            .await;
        assert_eq!(page["old_firmware"], true);
        assert_eq!(page["device"], Value::Null);
    }

    fn by_link(found: &Value, link: &str) -> Value {
        found
            .as_array()
            .unwrap()
            .iter()
            .find(|device| device["link"] == link)
            .cloned()
            .unwrap_or_else(|| panic!("{link} not in {found}"))
    }

    #[tokio::test]
    async fn devices_found_are_listed_and_a_found_device_is_set_up_on_a_connection_of_its_own() {
        let f = fixture();
        let (_osrp, profile) = f.connect_device();
        let other = crate::osrp_devices::tests::fake_device("5BA2");
        let old = crate::osrp_devices::tests::fake_device("7C1F");
        old.lock().unwrap().old_firmware = true;
        {
            f.reach
                .ports
                .lock()
                .unwrap()
                .insert("COM7".into(), other.clone());
            f.reach
                .network
                .lock()
                .unwrap()
                .insert("7C1F".into(), old.clone());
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
        let own = by_link(&found, "serial:COM3");
        assert_eq!(
            (&own["profile"], &own["uid"]),
            (&json!(true), &json!("F00D"))
        );
        // A serial port is not known to have an OSRP device until opened.
        let port = by_link(&found, "serial:COM7");
        assert_eq!(port["uid"], Value::Null);
        assert_eq!(port["usb"]["product"], "Pico 2");
        assert_eq!(port["usb"]["vid"], 0x2E8A);
        // A device on the network, as its announcement says.
        let announced = by_link(&found, "tcp:7C1F");
        assert_eq!(
            (
                &announced["name"],
                &announced["firmware"],
                &announced["proto"]
            ),
            (&json!("Keller"), &json!("1.2.0"), &json!("1.0"))
        );
        assert_eq!(announced["address"], "192.0.2.7:7350");
        let schema =
            json!({"type": "array", "items": {"$ref": "#/components/schemas/FoundDevice"}});
        assert_matches(schema, &found);
        // Listing connected to no device, not even the track profile's.
        assert_eq!(f.reach.opened.load(Ordering::SeqCst), 0);
        let greeted = profile.lock().unwrap().received.len();
        for fake in [&other, &old] {
            assert!(fake.lock().unwrap().received.is_empty());
        }
        // Nor does the page's summary of the track profile's device ask it.
        let (status, page) = f
            .send(admin, Method::GET, "/api/controller?brief=true", None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(page["device"]["uid"], "F00D");
        assert_eq!(profile.lock().unwrap().received.len(), greeted);

        // The found device, on a connection of its own.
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
        {
            let other = other.lock().unwrap();
            for never in ["CFG", "START", "OUT"] {
                assert!(other.received_starting(never).is_empty(), "{never}");
            }
            assert_eq!(other.received_starting("HELLO").len(), 1, "one connection");
        }
        let (_, found) = f
            .send(admin, Method::GET, "/api/controller/devices", None)
            .await;
        let managed = by_link(&found, "serial:COM7");
        assert_eq!(
            (&managed["managed"], &managed["uid"]),
            (&json!(true), &json!("5BA2"))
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

        // The one on the network runs a firmware of an older OSRP.
        let (status, json) = f
            .send(admin, Method::GET, "/api/controller?device=tcp:7C1F", None)
            .await;
        assert_eq!(
            (status, &test_support::code_of(&json)),
            (StatusCode::CONFLICT, &json!("old_firmware"))
        );
        let (status, _) = f
            .send(admin, Method::GET, "/api/controller?device=usb:1", None)
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn a_device_with_another_programs_configuration_is_left_as_it_is() {
        let f = fixture();
        let other = crate::osrp_devices::tests::fake_device("5BA2");
        other.lock().unwrap().cfg = Some("club2".into());
        f.reach
            .ports
            .lock()
            .unwrap()
            .insert("COM7".into(), other.clone());
        let admin = Some(f.admin.as_str());
        let (status, page) = f
            .send(
                admin,
                Method::GET,
                "/api/controller?device=serial:COM7",
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert_eq!(
            (&page["device"]["cfg"], &page["device"]["foreign_cfg"]),
            (&json!("club2"), &json!(true))
        );
        let (status, json) = f
            .send(
                admin,
                Method::POST,
                "/api/controller/restart?device=serial:COM7",
                None,
            )
            .await;
        assert_eq!(
            (status, &test_support::code_of(&json)),
            (StatusCode::CONFLICT, &json!("foreign_configuration"))
        );
        // A name does not touch its configuration, so it takes one.
        let (status, _) = f
            .send(
                admin,
                Method::PUT,
                "/api/controller/name?device=serial:COM7",
                Some(json!({"name": "Club"})),
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, page) = f
            .send(
                admin,
                Method::GET,
                "/api/controller?device=serial:COM7",
                None,
            )
            .await;
        assert_eq!(page["device"]["name"], "Club");
        // Its configuration stays.
        let other = other.lock().unwrap();
        assert_eq!(other.name, "Club");
        assert!(other.received_starting("BYE").is_empty());
        assert_eq!(other.cfg.as_deref(), Some("club2"));
    }

    #[tokio::test]
    async fn a_found_device_makes_way_for_a_connector_test_and_the_track_profile() {
        let f = fixture();
        let other = crate::osrp_devices::tests::fake_device("5BA2");
        f.reach
            .ports
            .lock()
            .unwrap()
            .insert("COM7".into(), other.clone());
        let admin = Some(f.admin.as_str());
        let path = "/api/controller?device=serial:COM7";
        let (status, _) = f.send(admin, Method::GET, path, None).await;
        assert_eq!(status, StatusCode::OK);
        f.found.take_for_test(&Device::Osrp("COM7".into())).unwrap();
        assert!(f.found.current().is_none());
        // A page still open is told why, and gets the device back after.
        let (status, json) = f.send(admin, Method::GET, path, None).await;
        assert_eq!(
            (status, &test_support::code_of(&json)),
            (StatusCode::CONFLICT, &json!("device_in_test"))
        );
        f.found.test_over();
        let (status, _) = f.send(admin, Method::GET, path, None).await;
        assert_eq!(status, StatusCode::OK);
        assert!(f.found.current().is_some());
        // The track profile uses the port now: let go long before it idles.
        let _osrp = f.connect_on(&f.app.link(), "COM7", |_| {});
        let until = Instant::now() + Duration::from_secs(10);
        while f.found.current().is_some() {
            assert!(Instant::now() < until, "the port is still held");
            thread::sleep(Duration::from_millis(10));
        }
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
    async fn the_track_profile_device_found_on_another_name_is_left_to_the_race() {
        let f = fixture();
        let (_osrp, profile) = f.connect_device();
        // The same device on another name, e.g. a link to its port: it is
        // known only once it answers, and then left at once, without BYE.
        f.reach
            .ports
            .lock()
            .unwrap()
            .insert("COM9".into(), profile.clone());
        let cfg = profile.lock().unwrap().cfg.clone();
        assert!(cfg.is_some());
        let (status, json) = f
            .send(
                Some(&f.admin),
                Method::GET,
                "/api/controller?device=serial:COM9",
                None,
            )
            .await;
        assert_eq!(
            (status, &test_support::code_of(&json)),
            (StatusCode::CONFLICT, &json!("profile_device"))
        );
        {
            let profile = profile.lock().unwrap();
            assert!(profile.received_starting("BYE").is_empty());
            assert_eq!(profile.cfg, cfg, "the race's configuration stays");
        }
        // Named by its port in another case, as Windows allows, it is the
        // race's device at once.
        let hellos = profile.lock().unwrap().received_starting("HELLO").len();
        let (_, page) = f
            .send(
                Some(&f.admin),
                Method::GET,
                "/api/controller?device=serial:com3",
                None,
            )
            .await;
        assert_eq!(page["chosen"], Value::Null);
        assert_eq!(
            profile.lock().unwrap().received_starting("HELLO").len(),
            hellos
        );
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
        let (main, start) = f.connect_on(&pit_link(f, "start"), "COM3", |_| {});
        let (second, pit) = f.connect_on(&pit_link(f, "pit"), "COM4", |fake| {
            fake.uid = "B0A7".into();
            change(fake);
        });
        ([main, second], start, pit)
    }

    /// The link of the chosen track profile's device `id`.
    fn pit_link(f: &Fixture, id: &str) -> crate::connector::Link {
        f.app
            .links()
            .get(&slotpilot_store::DeviceId::new(id).unwrap())
            .unwrap()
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
            .filter(|device| device["link"].as_str().unwrap().starts_with("profile:"))
            .map(|device| {
                (
                    device["link"].clone(),
                    device["profile_device"].clone(),
                    device["profile_name"].clone(),
                    device["uid"].clone(),
                    device["port"].clone(),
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
                ),
                (
                    json!("profile:pit"),
                    json!("pit"),
                    json!("Pit lane"),
                    json!("B0A7"),
                    json!("COM4"),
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
            (status, &test_support::code_of(&json)),
            (StatusCode::BAD_REQUEST, &json!("bad_request"))
        );
    }

    #[tokio::test]
    async fn a_device_of_the_track_profile_named_by_its_port_or_uid_is_managed_through_its_link() {
        let f = fixture();
        let (_osrp, _start, pit) = two_devices(&f, |_| {});
        f.reach
            .network
            .lock()
            .unwrap()
            .insert("B0A7".into(), pit.clone());
        let hellos = pit.lock().unwrap().received_starting("HELLO").len();
        let admin = Some(f.admin.as_str());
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
        let announced = by_link(&found, "tcp:B0A7");
        assert_eq!(announced["profile"], true);
        assert_eq!(announced["profile_device"], "pit");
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
                reached: crate::osrp_ble::BleReached::Advertised,
            },
            crate::osrp_ble::BleDeviceDto {
                name: Some("OSRP Attic".into()),
                uid: None,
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
                config: Box::new(WiringConfig::new(Vec::new())),
            },
        );
        let (_, found) = f
            .send(Some(&f.admin), Method::GET, "/api/controller/devices", None)
            .await;
        assert_eq!(links(&found)[0], "profile:simulator");
        assert_eq!(links(&found)[1..], all);
        assert_eq!(found[0]["uid"], Value::Null);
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
            (status, &test_support::code_of(&json)),
            (StatusCode::CONFLICT, &json!("no_osrp_device"))
        );
    }

    #[tokio::test]
    async fn the_pins_of_a_serial_device_opened_are_known_by_its_port() {
        let f = fixture();
        f.reach.ports.lock().unwrap().insert(
            "COM97".into(),
            crate::osrp_devices::tests::fake_device("5BA2"),
        );
        assert_eq!(f.app.known_pins_on_port("COM97", None, None), None);
        let (status, _) = f
            .send(
                Some(&f.admin),
                Method::GET,
                "/api/controller?device=serial:COM97",
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let known = f.app.known_pins_on_port("COM97", None, None).unwrap();
        assert_eq!(known.device_id, "5BA2");
        assert!(!known.pins.is_empty());
    }

    #[tokio::test]
    async fn no_connection_to_a_device_found_while_a_run_is_under_way() {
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
            (status, &test_support::code_of(&json)),
            (StatusCode::CONFLICT, &json!("not_in_setup"))
        );
        // Nor is any connected to to list it.
        let (_, found) = f
            .send(Some(&f.admin), Method::GET, "/api/controller/devices", None)
            .await;
        assert_eq!(found[0]["link"], "serial:COM7");
        assert_eq!(f.reach.opened.load(Ordering::SeqCst), 0);
    }

    /// A fake device that can be updated.
    fn updatable(fake: &mut FakeState) {
        fake.caps.push("update max=4096".into());
    }

    /// A fake device that never keeps a firmware on trial by itself.
    fn never_keeping(fake: &mut FakeState) {
        updatable(fake);
        fake.keep_after = Duration::from_secs(3_600);
    }

    fn test_image() -> Vec<u8> {
        "OSRP test image, version 0.2.0. "
            .bytes()
            .cycle()
            .take(300)
            .collect()
    }

    /// An ESP-IDF image of the version `0.2.0`.
    fn versioned_image() -> Vec<u8> {
        let mut image = crate::firmware::tests::esp_image(9, "0.2.0", "osc");
        image.resize(600, 0x5A);
        image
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
            if ["done", "failed"].contains(&status["state"].as_str().unwrap()) {
                return status;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "still running: {status}"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Waits until the update stands as `state`, which the fake device has
    /// to hold until then: `away_after_apply` for `restarting`,
    /// `never_keeping` for `confirming`.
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
            // How long the trial takes is told a moment after the state.
            let told = state != "confirming" || status["keep_in_s"].is_u64();
            if status["state"] == state && told {
                return status;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "never {state}: {status}"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Waits until the connection to the main device stands as `state`,
    /// which has to last until then.
    async fn link_in(f: &Fixture, state: DeviceState) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while f.app.link().status().state != state {
            assert!(std::time::Instant::now() < deadline, "never {state:?}");
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }

    async fn get(f: &Fixture, path: &str) -> (StatusCode, Value) {
        f.send(Some(&f.admin), Method::GET, path, None).await
    }

    #[tokio::test]
    async fn the_page_knows_its_devices_update_while_the_device_is_gone() {
        let f = fixture();
        let (_osrp, _start, pit) = two_devices(&f, |fake| {
            never_keeping(fake);
            fake.image_firmware = Some("0.2.0".into());
        });
        let (_, before) = get(&f, "/api/controller/firmware?device=profile:pit").await;
        assert_eq!(before["state"], "idle");
        assert_eq!(before["this_device"], false);
        f.send_bytes(
            "/api/controller/firmware?device=profile:pit",
            versioned_image(),
        )
        .await;
        update_in(&f, "confirming").await;
        // Its page has no device, and says why.
        let (status, page) = get(&f, "/api/controller?device=profile:pit").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(page["device"], Value::Null);
        assert_eq!(page["state"], "updating");
        let (_, update) = get(&f, "/api/controller/firmware?device=profile:pit").await;
        assert_eq!(update["this_device"], true, "{update}");
        // The other device's page is as ever.
        let (_, page) = get(&f, "/api/controller?device=profile:start").await;
        assert_eq!(page["state"], "connected");
        let (_, update) = get(&f, "/api/controller/firmware?device=profile:start").await;
        assert_eq!(update["this_device"], false);
        assert_eq!(update["state"], "confirming");
        let (_, found) = get(&f, "/api/controller/devices").await;
        assert_eq!(by_link(&found, "profile:pit")["updating"], true);
        assert_eq!(by_link(&found, "profile:start")["updating"], false);
        // Still so with the result, when it is not connected again yet.
        pit.lock().unwrap().crash();
        update_ended(&f).await;
        let (_, update) = get(&f, "/api/controller/firmware?device=profile:pit").await;
        assert_eq!(update["this_device"], true);
        assert_eq!(update["error"], "rolled_back");
        let (status, _) = get(&f, "/api/controller/firmware?device=nonsense").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn the_page_knows_the_update_of_a_found_device() {
        let f = fixture();
        let other = crate::osrp_devices::tests::fake_device("5BA2");
        {
            let mut other = other.lock().unwrap();
            never_keeping(&mut other);
            other.image_firmware = Some("0.2.0".into());
        }
        let ports = &f.reach.ports;
        ports.lock().unwrap().insert("COM7".into(), other.clone());
        f.send_bytes(
            "/api/controller/firmware?device=serial:COM7",
            versioned_image(),
        )
        .await;
        update_in(&f, "confirming").await;
        let (status, json) = get(&f, "/api/controller?device=serial:COM7").await;
        assert_eq!(
            (status, &test_support::code_of(&json)),
            (StatusCode::CONFLICT, &json!("update_running"))
        );
        // The same port in another spelling is the same device.
        for port in ["COM7", "com7"] {
            let path = format!("/api/controller/firmware?device=serial:{port}");
            assert_eq!(get(&f, &path).await.1["this_device"], true, "{port}");
        }
        let (_, update) = get(&f, "/api/controller/firmware?device=serial:COM8").await;
        assert_eq!(update["this_device"], false);
        let (_, update) = get(&f, "/api/controller/firmware").await;
        assert_eq!(update["this_device"], false);
        let (_, found) = get(&f, "/api/controller/devices").await;
        assert_eq!(by_link(&found, "serial:COM7")["updating"], true);
        other.lock().unwrap().keep();
        update_ended(&f).await;
        // Open again, it is known by its uid.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while get(&f, "/api/controller?device=serial:COM7").await.0 != StatusCode::OK {
            assert!(std::time::Instant::now() < deadline, "never opened again");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let (_, update) = get(&f, "/api/controller/firmware?device=serial:COM7").await;
        assert_eq!(update["this_device"], true);
        let (_, found) = get(&f, "/api/controller/devices").await;
        assert_eq!(by_link(&found, "serial:COM7")["updating"], false);
    }

    #[tokio::test]
    async fn an_update_restarts_the_device_before_its_trial() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| {
            updatable(fake);
            fake.image_firmware = Some("0.2.0".into());
            // Away until the test has seen it so.
            fake.away_after_apply = true;
        });
        f.send_bytes("/api/controller/firmware", versioned_image())
            .await;
        let status = update_in(&f, "restarting").await;
        assert_eq!(status["sent"], status["total"]);
        assert_eq!(status["firmware_after"], Value::Null);
        assert_eq!(status["sending_left_s"], Value::Null);
        fake.lock().unwrap().refuse_connections = 0;
        assert_eq!(update_ended(&f).await["state"], "done");
    }

    #[tokio::test]
    async fn the_firmware_is_checked_updated_and_kept() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| {
            never_keeping(fake);
            fake.image_firmware = Some("0.2.0".into());
        });
        let image = test_image();
        let (status, check) = f
            .send_bytes("/api/controller/firmware/check", image.clone())
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(check["fits"], true);
        assert_eq!(check["max"], 4096);
        assert_eq!(check["firmware"], "0.1.0");
        assert_eq!(check["image"]["old_osrp"], false);
        let (status, json) = f
            .send_bytes("/api/controller/firmware?version=0.2.0", image)
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{json}");
        // The race's connection lets go of the device, with BYE, while the
        // update has a connection of its own, and says why.
        link_in(&f, DeviceState::Updating).await;
        update_in(&f, "confirming").await;
        fake.lock().unwrap().keep();
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "done", "{status}");
        assert_eq!(status["firmware_before"], "0.1.0");
        assert_eq!(status["firmware_after"], "0.2.0");
        assert_eq!(status["sent"], 300);
        {
            let fake = fake.lock().unwrap();
            assert_eq!(fake.firmware, "0.2.0");
            assert!(!fake.trial, "kept");
            assert_eq!(fake.received_starting("UPDATE BEGIN").len(), 1);
            assert!(!fake.received_starting("BYE").is_empty());
        }
        // The race's connection comes back once the update let go.
        link_in(&f, DeviceState::Connecting).await;
        let schema = |name: &str| json!({"$ref": format!("#/components/schemas/{name}")});
        assert_matches(schema("FirmwareUpdate"), &status);
        assert_matches(schema("FirmwareCheck"), &check);
    }

    #[tokio::test]
    async fn the_firmware_goes_only_over_a_serial_link() {
        let f = fixture();
        let (device, fake) = FakeDevice::new();
        updatable(&mut fake.lock().unwrap());
        let options = slotpilot_cc_osrp::Options::default().over(Transport::Tcp);
        let osrp = slotpilot_cc_osrp::start(device, one_lane(), options).unwrap();
        f.app.link().connect_osrp(
            Device::OsrpTcp(OsrpTarget::Uid("F00D".into())),
            osrp.controller.clone(),
        );
        let (status, json) = f.send_bytes("/api/controller/firmware", test_image()).await;
        assert_eq!(
            (status, &test_support::code_of(&json)),
            (StatusCode::CONFLICT, &json!("serial_only"))
        );
        assert!(fake.lock().unwrap().received_starting("UPDATE").is_empty());
        assert!(fake.lock().unwrap().received_starting("BYE").is_empty());
    }

    #[tokio::test]
    async fn a_device_without_update_says_so() {
        let f = fixture();
        let (_osrp, _fake) = f.connect_device();
        let (status, json) = f
            .send_bytes("/api/controller/firmware/check", vec![1, 2, 3])
            .await;
        assert_eq!(
            (status, &test_support::code_of(&json)),
            (StatusCode::CONFLICT, &json!("unsupported"))
        );
        let (_, page) = f
            .send(Some(&f.admin), Method::GET, "/api/controller", None)
            .await;
        assert_eq!(page["device"]["update_max"], Value::Null);
    }

    #[tokio::test]
    async fn an_image_that_does_not_start_is_rolled_back_and_said_so() {
        let f = fixture();
        let (_osrp, _fake) = f.connect_with(|fake| {
            updatable(fake);
            fake.roll_back = true;
        });
        let (status, _) = f
            .send_bytes("/api/controller/firmware", versioned_image())
            .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "failed", "{status}");
        assert_eq!(status["error"], "rolled_back");
        assert_eq!(status["firmware_after"], "0.1.0");
    }

    #[tokio::test]
    async fn a_new_firmware_counts_only_once_kept_and_nothing_starts_meanwhile() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| {
            never_keeping(fake);
            fake.image_firmware = Some("0.2.0".into());
        });
        f.send_bytes("/api/controller/firmware", versioned_image())
            .await;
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
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "failed", "{status}");
        assert_eq!(status["error"], "rolled_back");
        assert_eq!(status["firmware_after"], "0.1.0");
        // The update's thread lets go of the race a moment after it said
        // how it ended.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while f.app.handle(r#"{"type":"start"}"#, staff)
            == Err(crate::protocol::ErrorCode::UpdateRunning)
        {
            assert!(std::time::Instant::now() < deadline, "still held");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    #[tokio::test]
    async fn a_device_that_does_not_keep_the_firmware_is_reported() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| {
            never_keeping(fake);
            fake.image_firmware = Some("0.2.0".into());
        });
        f.send_bytes("/api/controller/firmware", versioned_image())
            .await;
        let confirming = update_in(&f, "confirming").await;
        assert!(confirming["keep_in_s"].is_u64(), "{confirming}");
        f.updates.trial_over.store(true, Ordering::SeqCst);
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "failed", "{status}");
        assert_eq!(status["error"], "not_kept");
        assert!(fake.lock().unwrap().trial);
    }

    #[tokio::test]
    async fn a_firmware_on_trial_takes_no_update() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| {
            updatable(fake);
            fake.trial = true;
        });
        let (_, page) = f
            .send(Some(&f.admin), Method::GET, "/api/controller", None)
            .await;
        assert_eq!(page["device"]["trial"], true);
        let (status, json) = f
            .send_bytes("/api/controller/firmware", versioned_image())
            .await;
        assert_eq!(
            (status, &test_support::code_of(&json)),
            (StatusCode::CONFLICT, &json!("firmware_on_trial"))
        );
        assert!(fake.lock().unwrap().received_starting("BYE").is_empty());
    }

    #[tokio::test]
    async fn a_version_from_the_file_name_alone_never_makes_a_rollback() {
        let f = fixture();
        let (_osrp, _fake) = f.connect_with(|fake| {
            updatable(fake);
            fake.image_firmware = Some("0.2.0-pico".into());
        });
        // No version in the image; the name says another than it is.
        f.send_bytes("/api/controller/firmware?version=9.9.9", test_image())
            .await;
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "done", "{status}");
        assert_eq!(status["warning"], "other_version");
    }

    #[tokio::test]
    async fn the_firmware_of_a_further_device_is_updated_through_its_own_port() {
        let f = fixture();
        let (_osrp, start, pit) = two_devices(&f, |fake| {
            updatable(fake);
            fake.image_firmware = Some("0.2.0".into());
        });
        let (status, json) = f
            .send_bytes(
                "/api/controller/firmware?device=profile:pit",
                versioned_image(),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{json}");
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "done", "{status}");
        assert_eq!(status["uid"], "B0A7");
        assert_eq!(status["firmware_after"], "0.2.0");
        assert_eq!(pit.lock().unwrap().firmware, "0.2.0");
        let start = start.lock().unwrap();
        assert_eq!(start.firmware, "0.1.0");
        assert!(start.received_starting("BYE").is_empty(), "left alone");
    }

    #[tokio::test]
    async fn the_firmware_of_a_found_device_is_updated_on_a_connection_of_its_own() {
        let f = fixture();
        let other = crate::osrp_devices::tests::fake_device("5BA2");
        {
            let mut other = other.lock().unwrap();
            updatable(&mut other);
            other.image_firmware = Some("0.2.0".into());
        }
        f.reach
            .ports
            .lock()
            .unwrap()
            .insert("COM7".into(), other.clone());
        let (status, json) = f
            .send_bytes(
                "/api/controller/firmware?device=serial:COM7",
                versioned_image(),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{json}");
        let status = update_ended(&f).await;
        assert_eq!(status["state"], "done", "{status}");
        assert_eq!(status["uid"], "5BA2");
        assert_eq!(status["firmware_after"], "0.2.0");
        assert_eq!(other.lock().unwrap().firmware, "0.2.0");
    }

    #[tokio::test]
    async fn images_of_another_board_or_an_older_osrp_are_refused() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(updatable);
        let image = crate::firmware::tests::marked_image("pico2w", "0.4.0", 0);
        let (_, check) = f
            .send_bytes("/api/controller/firmware/check", image.clone())
            .await;
        assert_eq!(check["image"]["board"], "pico2w");
        assert_eq!(check["image"]["version"], "0.4.0");
        assert_eq!(check["board_matches"], false);
        let (status, json) = f.send_bytes("/api/controller/firmware", image).await;
        assert_eq!(
            (status, &test_support::code_of(&json)),
            (StatusCode::CONFLICT, &json!("wrong_board"))
        );
        let mut old = vec![0u8; 64];
        old.extend_from_slice(b"\x7fOSC image mark\x02fake");
        old.resize(256, 0);
        let (_, check) = f
            .send_bytes("/api/controller/firmware/check", old.clone())
            .await;
        assert_eq!(check["image"]["old_osrp"], true);
        let (status, json) = f.send_bytes("/api/controller/firmware", old).await;
        assert_eq!(
            (status, &test_support::code_of(&json)),
            (StatusCode::CONFLICT, &json!("old_osrp_image"))
        );
        assert!(fake.lock().unwrap().received_starting("UPDATE").is_empty());
    }

    #[tokio::test]
    async fn a_due_image_for_the_cable_is_refused_as_an_update() {
        let f = fixture();
        let (_osrp, fake) = f.connect_with(|fake| {
            updatable(fake);
            fake.board = "arduino-due".into();
        });
        let cable = crate::firmware::tests::marked_image("arduino-due", "0.4.0", 0x0008_0151);
        let (_, check) = f
            .send_bytes("/api/controller/firmware/check", cable.clone())
            .await;
        assert_eq!(check["board_matches"], true);
        assert_eq!(check["image"]["update_image"], false);
        let (status, json) = f.send_bytes("/api/controller/firmware", cable).await;
        assert_eq!(
            (status, &test_support::code_of(&json)),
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
        let (_, fake) = FakeDevice::new();
        {
            let mut fake = fake.lock().unwrap();
            fake.caps.push("update".into());
            fake.update_chunk = 16;
        }
        // A run about to begin while the image is sent: `BEGIN` and six of
        // the 250 blocks, then no more. The guard counts by itself, as the
        // whole image may be out before this thread runs again.
        let asked = std::sync::atomic::AtomicUsize::new(0);
        let updates = FirmwareUpdates::default();
        let opened = fake.clone();
        let (finished, ended) = std::sync::mpsc::channel();
        let job = UpdateJob {
            link: "serial:COM7".into(),
            image: (0..4_000).map(|i| (i % 251) as u8).collect(),
            image_version: None,
            named_version: Some("0.2.0".into()),
            open: Box::new(move || {
                let stream = FakeDevice::connect(&opened).map_err(osrp::OpenError::Connect)?;
                let options = osrp::Options::new(UPDATE_TIMING).over(Transport::Serial);
                osrp::manage(stream, options)
            }),
            finish: Box::new(move || {
                let _ = finished.send(());
            }),
            guard: Arc::new(move || asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < 7),
        };
        let before = {
            let stream = FakeDevice::connect(&fake).unwrap();
            let device = osrp::manage(stream, osrp::Options::default()).unwrap();
            let hello = device.controller.hello();
            device.controller.close();
            hello
        };
        assert!(updates.start(&before, job));
        ended.recv_timeout(Duration::from_secs(10)).unwrap();
        assert!(!updates.running());
        let status = updates.status();
        assert_eq!(status.state, crate::firmware::UpdateState::Failed);
        assert_eq!(status.error.as_deref(), Some("not_in_setup"));
        // Nothing more went out, APPLY least of all.
        let fake = fake.lock().unwrap();
        assert_eq!(fake.received_starting("UPDATE DATA").len(), 6);
        assert!(fake.received_starting("UPDATE END").is_empty());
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
