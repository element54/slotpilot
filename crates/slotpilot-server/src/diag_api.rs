//! The JSON HTTP API under `/api/diagnostics` for the administrators'
//! pages that test the wiring: the inputs and outputs of the controller
//! the chosen track profile names, and its relays switched by hand in
//! setup; and the connector test ([`ConnectorTest`]).
//! `Api` in `ui/src/lib/api/client.ts` calls it (types in
//! `ui/src/lib/api/controllers.ts`).

use axum::Json;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use serde::{Deserialize, Serialize};
use slotpilot_cc_wiring::serial::{self, PortName};
use slotpilot_store::{ControllerChoice, ControllerKind, DeviceId, Role};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::{App, Diagnostics, KnownPinsDto, LampTestError, PinNameDto, PowerTestError};
use crate::auth::{Auth, unix_now};
use crate::carrera_cu::CuSearchDto;
use crate::connector::{Attach, OsrpBluetooth, OsrpNetwork};
use crate::connector_test::{ConnectorTest, PinChoice, SimAction, TestError, TestSpec, TestStatus};
use crate::describe::ReadError;
use crate::openapi::{NeedsLogin, TrackControllerFormat};
use crate::osrp_ble::SearchDto;
use crate::protocol::LampDto;

#[derive(Clone)]
pub struct DiagState {
    pub auth: Auth,
    pub app: App,
    pub test: ConnectorTest,
    pub osrp: OsrpNetwork,
    pub bluetooth: OsrpBluetooth,
    pub cu_bluetooth: crate::carrera_cu::CuBluetooth,
}

pub fn router(state: DiagState) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(state)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<DiagState> {
    OpenApiRouter::new()
        .routes(routes!(track))
        .routes(routes!(power))
        .routes(routes!(lights))
        .routes(routes!(ports))
        .routes(routes!(host))
        .routes(routes!(osrp_devices))
        .routes(routes!(ble_search, ble_search_start))
        .routes(routes!(cu_search, cu_search_start))
        .routes(routes!(known_pins, read_pins))
        .routes(routes!(switch_latency, clear_latency))
        .routes(routes!(test_status, test_start, test_stop))
        .routes(routes!(test_raw))
        .routes(routes!(test_outputs))
        .routes(routes!(test_pins))
        .routes(routes!(test_sim))
}

/// Runs `work` where it may block, after checking that an administrator
/// is logged in.
async fn admin<T: Send + 'static>(
    state: &DiagState,
    headers: &HeaderMap,
    work: impl FnOnce(&DiagState) -> Result<T, ApiError> + Send + 'static,
) -> ApiResult<T> {
    let state = state.clone();
    let token = credential(headers);
    let result = tokio::task::spawn_blocking(move || {
        state.auth.require_role(token.as_deref(), Role::Admin)?;
        work(&state)
    })
    .await;
    result.unwrap_or_else(|error| {
        tracing::error!("{error}");
        Err(ApiError::Code(ErrorCode::Internal))
    })
}

/// The track test
///
/// The chosen track profile, its controller and the levels of its inputs
/// and outputs, the track power per lane, and how long passes took to
/// show.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/diagnostics/track",
    tag = "diagnostics",
    operation_id = "getTrackDiagnostics",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The track test", body = Diagnostics), NeedsLogin)
)]
async fn track(State(state): State<DiagState>, headers: HeaderMap) -> ApiResult<Json<Diagnostics>> {
    admin(&state, &headers, |state| {
        state.app.track_is_tested();
        Ok(Json(state.app.diagnostics()))
    })
    .await
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct PinsQuery {
    /// A track profile's id: the device its main device connected to
    /// last, or with `device` the device that one of its devices did.
    track: Option<String>,
    /// With `track`, the id of a device of that track profile; else, or
    /// if that device never connected, a device's own id, e.g. an OSRP
    /// device's uid, `cockpitxp-due:<port>` or `cockpitxp-usb-box:<box number>`.
    device: Option<String>,
    /// A serial port, by any of its names: the OSRP device last seen on
    /// it, unless another USB device is plugged in there now. A port no
    /// OSRP device was seen on yet gives the device that `track`, with
    /// `device` or its main device, connected to last, if that is saved
    /// with this port.
    port: Option<String>,
}

/// The pins a device named
///
/// The pins a device named when it was last connected, for the track
/// profile editor; `null` if none is known.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/diagnostics/pins",
    tag = "diagnostics",
    operation_id = "getKnownPins",
    extensions(("x-stability" = json!("experimental"))),
    params(PinsQuery),
    responses(
        (status = OK, description = "The pins, or `null`", body = Option<KnownPinsDto>),
        NeedsLogin,
    )
)]
async fn known_pins(
    State(state): State<DiagState>,
    headers: HeaderMap,
    Query(query): Query<PinsQuery>,
) -> ApiResult<Json<Option<KnownPinsDto>>> {
    admin(&state, &headers, move |state| {
        let (track, device) = (query.track.as_deref(), query.device.as_deref());
        Ok(Json(match query.port.as_deref().map(str::trim) {
            None | Some("") => state.app.known_pins(track, device),
            Some(port) => state.app.known_pins_on_port(port, track, device),
        }))
    })
    .await
}

/// The device whose pins to read.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = PinsRead)]
struct ReadPinsBody {
    /// Where the device is, as a track profile's device names it.
    #[schema(value_type = TrackControllerFormat)]
    connection: ControllerChoice,
}

/// What a device said about itself when it was asked for its pins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = DevicePins)]
struct DevicePinsDto {
    /// The device's own id, as for `GET /api/diagnostics/pins`; empty if
    /// nothing tells it apart.
    device_id: String,
    /// Every pin the device has, by number, as an input, an output or
    /// both.
    pins: Vec<PinNameDto>,
    /// When the device answered, in seconds since the Unix epoch.
    seen_at_s: i64,
    /// Its firmware version, as it gives it; `null` if it does not say.
    #[schema(required = true)]
    firmware: Option<String>,
}

fn read_error(error: ReadError) -> ApiError {
    match error {
        ReadError::Refused(refused) => test_error(refused),
        ReadError::Failed(failure) => {
            let reason = serde_json::to_value(failure.error).unwrap_or_default();
            let problem = ApiError::Code(ErrorCode::DeviceNotRead)
                .with_reason(reason.as_str().unwrap_or_default());
            match failure.detail {
                Some(detail) => problem.with_detail(detail),
                None => problem,
            }
        }
    }
}

/// Read a device's pins
///
/// Asks a device which inputs and outputs it has, for the track profile
/// editor, also if no track profile uses it yet or its wiring does not
/// fit. The device is not configured and no output is set; what a board
/// does by itself when its port opens (an Arduino Due restarts, which
/// takes a few seconds) is up to the board. The answer is kept, so `GET`
/// gives it from now on. Which kinds of device can be asked is in
/// `reads_pins` of `GET /api/diagnostics/host`.
///
/// Only in setup, since it takes the service's connections to the device
/// meanwhile, as a connector test does; they are resumed afterwards.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/diagnostics/pins",
    tag = "diagnostics",
    operation_id = "readPins",
    extensions(("x-stability" = json!("experimental"))),
    request_body = ReadPinsBody,
    responses(
        (status = OK, description = "The pins", body = DevicePinsDto),
        (status = BAD_REQUEST, description = "Not the expected JSON, or a connection that leads \
                                              nowhere (`bad_request`)"),
        (status = CONFLICT, description = "Not in setup (`not_in_setup`), a connector test runs or \
                                           another device is being asked (`test_running`), the \
                                           pins of this kind of device cannot be read \
                                           (`unsupported`), a firmware update runs \
                                           (`update_running`), or a request is still working \
                                           with an OSRP device found (`device_busy`)"),
        (status = BAD_GATEWAY, description = "The device could not be opened or did not say \
                                              (`device_not_read`); `reason` names why"),
        NeedsLogin,
    )
)]
async fn read_pins(
    State(state): State<DiagState>,
    headers: HeaderMap,
    body: Result<Json<ReadPinsBody>, JsonRejection>,
) -> ApiResult<Json<DevicePinsDto>> {
    let Json(body) = body?;
    admin(&state, &headers, move |state| {
        if !state.app.waits_in_setup() {
            return Err(ApiError::Code(ErrorCode::NotInSetup));
        }
        let info = state
            .test
            .read_pins(&Attach::of(&body.connection))
            .map_err(read_error)?;
        Ok(Json(DevicePinsDto {
            device_id: info.device_id.unwrap_or_default(),
            pins: info.pins.into_iter().map(PinNameDto::from).collect(),
            seen_at_s: unix_now(),
            firmware: info.firmware,
        }))
    })
    .await
}

/// Whether passes are measured.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = LatencySwitch)]
struct LatencyBody {
    on: bool,
}

/// Switch measuring how long passes take to show
///
/// It is off after every start of the service; switching it off forgets
/// the probes sent, not the measurements.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/diagnostics/latency",
    tag = "diagnostics",
    operation_id = "switchLatency",
    extensions(("x-stability" = json!("experimental"))),
    request_body = LatencyBody,
    responses(
        (status = NO_CONTENT, description = "Switched"),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        NeedsLogin,
    )
)]
async fn switch_latency(
    State(state): State<DiagState>,
    headers: HeaderMap,
    body: Result<Json<LatencyBody>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let Json(body) = body?;
    admin(&state, &headers, move |state| {
        state.app.set_latency(body.on);
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Forget how long passes took to show
///
/// E.g. before a race.
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/diagnostics/latency",
    tag = "diagnostics",
    operation_id = "clearLatency",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = NO_CONTENT, description = "Forgotten"), NeedsLogin)
)]
async fn clear_latency(
    State(state): State<DiagState>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    admin(&state, &headers, |state| {
        state.app.clear_latency();
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// A lane's relay to switch.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = LanePower)]
struct PowerBody {
    /// Counting from 0.
    lane: usize,
    on: bool,
}

/// Switch a lane's relay
///
/// By hand, in setup only; the race takes the power back when it leaves
/// setup.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/diagnostics/track/power",
    tag = "diagnostics",
    operation_id = "switchLanePower",
    extensions(("x-stability" = json!("experimental"))),
    request_body = PowerBody,
    responses(
        (status = OK, description = "The track test after switching", body = Diagnostics),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = NOT_FOUND, description = "No such lane (`unknown_lane`)"),
        (status = CONFLICT, description = "Not in setup (`not_in_setup`), the controller is not \
                                           connected (`not_connected`), or the lane has no \
                                           relay (`no_relay`)"),
        NeedsLogin,
    )
)]
async fn power(
    State(state): State<DiagState>,
    headers: HeaderMap,
    body: Result<Json<PowerBody>, JsonRejection>,
) -> ApiResult<Json<Diagnostics>> {
    let Json(body) = body?;
    admin(&state, &headers, move |state| {
        let app = &state.app;
        app.set_lane_power(body.lane, body.on).map_err(|error| {
            ApiError::Code(match error {
                PowerTestError::NotInSetup => ErrorCode::NotInSetup,
                PowerTestError::NotConnected => ErrorCode::NotConnected,
                PowerTestError::UnknownLane => ErrorCode::UnknownLane,
                PowerTestError::NoRelay => ErrorCode::NoRelay,
            })
        })?;
        Ok(Json(app.diagnostics()))
    })
    .await
}

/// A lamp of an LED start light to light.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = LampTest)]
struct LampBody {
    /// The LED start light's id in the track profile.
    device: DeviceId,
    /// The lamp to light alone; `null` turns all LEDs off.
    #[schema(required = true)]
    lamp: Option<LampDto>,
}

/// Light a lamp of an LED start light
///
/// Alone, to see which LEDs it has, in setup only; the lights of the race
/// take over when it leaves setup.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/diagnostics/track/lights",
    tag = "diagnostics",
    operation_id = "testStartLight",
    extensions(("x-stability" = json!("experimental"))),
    request_body = LampBody,
    responses(
        (status = OK, description = "The track test after switching", body = Diagnostics),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = CONFLICT, description = "Not in setup (`not_in_setup`), the device is not \
                                           connected (`not_connected`), or it is no LED start \
                                           light of the track profile (`unsupported`)"),
        NeedsLogin,
    )
)]
async fn lights(
    State(state): State<DiagState>,
    headers: HeaderMap,
    body: Result<Json<LampBody>, JsonRejection>,
) -> ApiResult<Json<Diagnostics>> {
    let Json(body) = body?;
    admin(&state, &headers, move |state| {
        let app = &state.app;
        app.test_lamp(&body.device, body.lamp).map_err(|error| {
            ApiError::Code(match error {
                LampTestError::NotInSetup => ErrorCode::NotInSetup,
                LampTestError::NotConnected => ErrorCode::NotConnected,
                LampTestError::Unsupported => ErrorCode::Unsupported,
            })
        })?;
        Ok(Json(app.diagnostics()))
    })
    .await
}

/// Serial ports
///
/// The serial ports of the service machine, to choose one for a test; USB
/// ports first, each with what its USB descriptors say. On Linux each port
/// is followed by its links in `/dev/serial/by-id` (e.g.
/// `/dev/serial/by-id/usb-Raspberry_Pi_Pico_E6614103E7-if00`), with the
/// same USB details: names that stay the same when the board is plugged in
/// again. Only listed, never opened: what device answers on a port is known
/// only once it is.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/diagnostics/ports",
    tag = "diagnostics",
    operation_id = "listSerialPorts",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The ports", body = Vec<SerialPortDto>), NeedsLogin)
)]
async fn ports(
    State(state): State<DiagState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<SerialPortDto>>> {
    admin(&state, &headers, |_| {
        let ports = listed_ports(serial::ports(), &serial::by_id_links());
        Ok(Json(ports.iter().map(SerialPortDto::of).collect()))
    })
    .await
}

/// What the service machine has that a device kind needs, and what the
/// service can do with a device kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ServiceHost)]
pub struct HostDto {
    /// It is a Raspberry Pi, so a track may be wired to its own GPIO pins
    /// (`rpi_gpio`). Elsewhere such a track profile can be edited, but not
    /// connected.
    pub rpi_gpio: bool,
    /// The kinds of device whose pins can be read without connecting them
    /// for a track (`POST /api/diagnostics/pins`), as a track profile's
    /// `connection` names them in `kind`.
    pub reads_pins: Vec<ControllerKind>,
}

/// What the service machine offers
///
/// Which kinds of device that are part of the machine itself the service
/// could connect to here, and which kinds it can ask for their pins.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/diagnostics/host",
    tag = "diagnostics",
    operation_id = "getServiceHost",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "What it offers", body = HostDto), NeedsLogin)
)]
async fn host(State(state): State<DiagState>, headers: HeaderMap) -> ApiResult<Json<HostDto>> {
    admin(&state, &headers, |state| {
        Ok(Json(HostDto {
            rpi_gpio: slotpilot_cc_rpigpio::available(),
            reads_pins: state.test.readable_kinds(),
        }))
    })
    .await
}

/// A serial port of the service machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = SerialPort)]
pub struct SerialPortDto {
    /// Its name, as a track profile names it, e.g. `/dev/ttyACM0`,
    /// `/dev/serial/by-id/usb-Raspberry_Pi_Pico_E6614103E7-if00` or `COM3`.
    pub name: String,
    /// It is a USB port, where a board is plugged in.
    pub usb: bool,
    /// What the USB device's descriptors say; `null` where the system does
    /// not tell (e.g. not a USB port).
    #[schema(required = true)]
    pub device: Option<UsbDeviceDto>,
}

impl SerialPortDto {
    fn of(port: &PortName) -> SerialPortDto {
        SerialPortDto {
            name: port.name.clone(),
            usb: port.usb,
            device: port.device.as_ref().map(UsbDeviceDto::of),
        }
    }
}

/// The USB device behind a serial port, as its descriptors say (read
/// without opening the port). It names the chip the port is on, which need
/// not be the board's own, so it never tells which OSRP device answers
/// there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = UsbDevice)]
pub struct UsbDeviceDto {
    /// The vendor id.
    pub vid: u16,
    /// The product id.
    pub pid: u16,
    #[schema(required = true)]
    pub manufacturer: Option<String>,
    #[schema(required = true)]
    pub product: Option<String>,
    #[schema(required = true)]
    pub serial_number: Option<String>,
}

impl UsbDeviceDto {
    pub fn of(device: &serial::UsbDevice) -> UsbDeviceDto {
        UsbDeviceDto {
            vid: device.vid,
            pid: device.pid,
            manufacturer: device.manufacturer.clone(),
            product: device.product.clone(),
            serial_number: device.serial_number.clone(),
        }
    }
}

/// An OSRP device found on the network.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = OsrpDevice)]
struct OsrpDeviceDto {
    uid: String,
    #[schema(required = true)]
    name: Option<String>,
    #[schema(required = true)]
    board: Option<String>,
    #[schema(required = true)]
    firmware: Option<String>,
    #[schema(required = true)]
    proto: Option<String>,
    host: String,
    port: u16,
    addresses: Vec<String>,
}

/// OSRP devices on the network
///
/// The OSRP devices found on the network so far (by mDNS); the first call
/// starts looking, so a page asks again a moment later.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/diagnostics/osrp",
    tag = "diagnostics",
    operation_id = "listOsrpDevices",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The devices", body = Vec<OsrpDeviceDto>), NeedsLogin)
)]
async fn osrp_devices(
    State(state): State<DiagState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<OsrpDeviceDto>>> {
    admin(&state, &headers, |state| {
        let devices = state.osrp.devices().map_err(|e| {
            tracing::error!("cannot look for OSRP devices: {e}");
            ApiError::Code(ErrorCode::Internal)
        })?;
        Ok(Json(
            devices
                .into_iter()
                .map(|found| OsrpDeviceDto {
                    addresses: found
                        .socket_addrs()
                        .iter()
                        .map(|address| address.ip().to_string())
                        .collect(),
                    uid: found.uid,
                    name: found.name,
                    board: found.board,
                    firmware: found.firmware,
                    proto: found.proto,
                    host: found.host.trim_end_matches('.').to_owned(),
                    port: found.port,
                })
                .collect(),
        ))
    })
    .await
}

/// OSRP devices over Bluetooth LE
///
/// The last search for OSRP devices nearby over Bluetooth LE: their
/// advertised names, their uids where known and how each is known;
/// `searching` while one runs.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/diagnostics/ble",
    tag = "diagnostics",
    operation_id = "getBleSearch",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The search", body = SearchDto), NeedsLogin)
)]
async fn ble_search(
    State(state): State<DiagState>,
    headers: HeaderMap,
) -> ApiResult<Json<SearchDto>> {
    admin(&state, &headers, |state| Ok(Json(state.bluetooth.search()))).await
}

/// Search for OSRP devices over Bluetooth LE
///
/// Scans for a few seconds for devices offering the OSRP service, without
/// connecting to any: each one's uid comes from its scan response, or else
/// from when the service last reached it. `GET` tells how it goes. Not
/// while a run is under way.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/diagnostics/ble",
    tag = "diagnostics",
    operation_id = "searchBleDevices",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = NO_CONTENT, description = "Searching"),
        (status = CONFLICT, description = "A run is under way (`not_in_setup`)"),
        NeedsLogin,
    )
)]
async fn ble_search_start(
    State(state): State<DiagState>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    admin(&state, &headers, |state| {
        if !state.app.in_setup() || !state.bluetooth.start_search() {
            return Err(ApiError::Code(ErrorCode::NotInSetup));
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// The search for Carrera Control Units over Bluetooth LE
///
/// What the last search found (`POST` starts one) and whether one runs.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/diagnostics/carrera-cu-ble",
    tag = "diagnostics",
    operation_id = "getCarreraCuSearch",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The search", body = CuSearchDto), NeedsLogin)
)]
async fn cu_search(
    State(state): State<DiagState>,
    headers: HeaderMap,
) -> ApiResult<Json<CuSearchDto>> {
    admin(&state, &headers, |state| {
        Ok(Json(state.cu_bluetooth.search()))
    })
    .await
}

/// Search for Carrera Control Units over Bluetooth LE
///
/// Scans for a few seconds for Carrera AppConnect at a Control Unit, by its
/// name or service, without connecting to any; `GET` tells how it goes.
/// Not while a run is under way.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/diagnostics/carrera-cu-ble",
    tag = "diagnostics",
    operation_id = "searchCarreraCus",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = NO_CONTENT, description = "Searching"),
        (status = CONFLICT, description = "A run is under way (`not_in_setup`)"),
        NeedsLogin,
    )
)]
async fn cu_search_start(
    State(state): State<DiagState>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    admin(&state, &headers, |state| {
        if !state.app.in_setup() || !state.cu_bluetooth.start_search() {
            return Err(ApiError::Code(ErrorCode::NotInSetup));
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Sorts ports as people look for them: USB ports first, where a board
/// is plugged in, and numbers in their order (`ttyS2` before `ttyS10`).
/// `ports` in the order to offer them (see [`sort_ports`]), each followed by
/// the stable `links` (path, port it resolves to) that lead to it.
fn listed_ports(mut ports: Vec<PortName>, links: &[(String, String)]) -> Vec<PortName> {
    sort_ports(&mut ports);
    serial::with_links(ports, links)
}

fn sort_ports(ports: &mut [PortName]) {
    fn key(port: &PortName) -> (bool, String, u64) {
        let name = &port.name;
        let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let (stem, number) = name.split_at(name.len() - digits);
        (!port.usb, stem.to_owned(), number.parse().unwrap_or(0))
    }
    ports.sort_by_cached_key(key);
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct After {
    /// The log entries from this `seq` on; 0 if left out.
    #[serde(default)]
    after: u64,
}

/// The connector test
///
/// How the connector test stands, with the log from `after` on. A test no
/// page asks about for 30 s ends.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/diagnostics/connector",
    tag = "diagnostics",
    operation_id = "getConnectorTest",
    extensions(("x-stability" = json!("experimental"))),
    params(After),
    responses(
        (status = OK, description = "The test", body = TestStatus),
        (status = BAD_REQUEST, description = "`after` is no number (`bad_request`)"),
        NeedsLogin,
    )
)]
async fn test_status(
    State(state): State<DiagState>,
    headers: HeaderMap,
    query: Result<Query<After>, QueryRejection>,
) -> ApiResult<Json<TestStatus>> {
    let Ok(Query(After { after })) = query else {
        return Err(ApiError::Code(ErrorCode::BadRequest));
    };
    admin(&state, &headers, move |state| {
        Ok(Json(state.test.status(after)))
    })
    .await
}

/// The connector to test, as a page sends it: the connection as a track
/// profile's device names it, optionally which device of the track profile
/// it is, and whether raw bytes are logged. The simulator plays what its
/// options say. An OSRP device's pins are set up
/// at first as what each can be, then as chosen
/// (`PUT /api/diagnostics/connector/pins`).
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = ConnectorTestStart)]
#[serde(deny_unknown_fields)]
struct StartBody {
    /// As a track profile device's `connection`, checked the same way.
    #[schema(value_type = TrackControllerFormat)]
    connection: ControllerChoice,
    /// The id of the track profile's device being tested, e.g. when its
    /// page tests a device of the profile; only shown back in the test's
    /// status (`device`), not checked against any profile. Missing: none.
    #[serde(default)]
    device: Option<DeviceId>,
    /// The simulator's lanes, 1 to 8: needed with the simulator, refused
    /// with any other controller (a track profile has them in its lanes).
    #[serde(default)]
    #[schema(minimum = 1, maximum = 8)]
    lanes: Option<usize>,
    /// Whether raw bytes are logged. Missing: no.
    #[serde(default)]
    raw: bool,
}

fn test_error(error: TestError) -> ApiError {
    ApiError::Code(match error {
        TestError::Running => ErrorCode::TestRunning,
        TestError::NotRunning => ErrorCode::TestNotRunning,
        TestError::Unsupported => ErrorCode::Unsupported,
        TestError::Invalid => ErrorCode::BadRequest,
        TestError::UpdateRunning => ErrorCode::UpdateRunning,
        TestError::DeviceBusy => ErrorCode::DeviceBusy,
    })
}

/// Start a connector test
///
/// Only in setup, since a test of a controller takes the service's
/// connections to it, the race's and the OSRP devices page's, until it
/// ends.
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/diagnostics/connector",
    tag = "diagnostics",
    operation_id = "startConnectorTest",
    extensions(("x-stability" = json!("experimental"))),
    request_body = StartBody,
    responses(
        (status = NO_CONTENT, description = "Started; `GET` tells how it goes"),
        (status = BAD_REQUEST, description = "Not the expected JSON, or settings that make no \
                                              sense (`bad_request`)"),
        (status = CONFLICT, description = "Not in setup (`not_in_setup`), a test runs \
                                           (`test_running`), the connector has no test, as \
                                           an LED start light (`unsupported`), or, for a \
                                           controller, a firmware update runs \
                                           (`update_running`) or a request is still working \
                                           with an OSRP device found (`device_busy`)"),
        NeedsLogin,
    )
)]
async fn test_start(
    State(state): State<DiagState>,
    headers: HeaderMap,
    body: Result<Json<StartBody>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let Json(body) = body?;
    admin(&state, &headers, move |state| {
        if !state.app.waits_in_setup() {
            return Err(ApiError::Code(ErrorCode::NotInSetup));
        }
        let StartBody {
            connection,
            device,
            lanes,
            raw,
        } = body;
        let spec = match (Attach::of(&connection), lanes) {
            (Attach::Simulator(options), Some(lanes)) => TestSpec::Simulator { lanes, options },
            (Attach::Device(device), None) => TestSpec::Hardware { device },
            _ => return Err(ApiError::Code(ErrorCode::BadRequest)),
        };
        state.test.start(spec, raw, device).map_err(test_error)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Stop the connector test
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/diagnostics/connector",
    tag = "diagnostics",
    operation_id = "stopConnectorTest",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = NO_CONTENT, description = "Stopped"),
        (status = CONFLICT, description = "No test runs (`test_not_running`)"),
        NeedsLogin,
    )
)]
async fn test_stop(State(state): State<DiagState>, headers: HeaderMap) -> ApiResult<StatusCode> {
    admin(&state, &headers, |state| {
        state.test.stop().map_err(test_error)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Whether raw bytes are logged.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = RawLogging)]
struct RawBody {
    on: bool,
}

/// Log raw bytes in the connector test, or not
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/diagnostics/connector/raw",
    tag = "diagnostics",
    operation_id = "setConnectorTestRaw",
    extensions(("x-stability" = json!("experimental"))),
    request_body = RawBody,
    responses(
        (status = NO_CONTENT, description = "Switched"),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        NeedsLogin,
    )
)]
async fn test_raw(
    State(state): State<DiagState>,
    headers: HeaderMap,
    body: Result<Json<RawBody>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let Json(body) = body?;
    admin(&state, &headers, move |state| {
        state.test.set_raw(body.on);
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// How the pins of the device under test are to be set up.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = TestPins)]
struct PinsBody {
    /// Each pin to set up; a pin not listed is off.
    pins: Vec<PinChoice>,
}

/// Set up the pins of the device under test
///
/// Each pin as an input (with its pull resistor), an output or off; a pin
/// not listed is off. The connection to the device opens again with them,
/// which `GET` shows as connecting. Only for OSRP devices: the Cockpit-XP
/// controllers' pins are what they are.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/diagnostics/connector/pins",
    tag = "diagnostics",
    operation_id = "setConnectorTestPins",
    extensions(("x-stability" = json!("experimental"))),
    request_body = PinsBody,
    responses(
        (status = NO_CONTENT, description = "Set up; the connection opens again"),
        (status = BAD_REQUEST, description = "Not the expected JSON, a pin the device lacks, one \
                                              given twice or one it cannot set up so \
                                              (`bad_request`)"),
        (status = CONFLICT, description = "No test runs (`test_not_running`), or its \
                                           controller's pins cannot be set up \
                                           (`unsupported`)"),
        NeedsLogin,
    )
)]
async fn test_pins(
    State(state): State<DiagState>,
    headers: HeaderMap,
    body: Result<Json<PinsBody>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let Json(body) = body?;
    admin(&state, &headers, move |state| {
        state.test.set_pins(&body.pins).map_err(test_error)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// The outputs of the controller under test.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = TestOutputs)]
struct OutputsBody {
    /// Every output's level, `true` high; `null` hands them back.
    outputs: Option<Vec<bool>>,
}

/// Set the outputs of the controller under test
///
/// Directly, or hands them back.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/diagnostics/connector/outputs",
    tag = "diagnostics",
    operation_id = "setConnectorTestOutputs",
    extensions(("x-stability" = json!("experimental"))),
    request_body = OutputsBody,
    responses(
        (status = NO_CONTENT, description = "Set"),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = CONFLICT, description = "No test runs (`test_not_running`), or the controller \
                                           cannot do this or has another number of outputs \
                                           (`unsupported`)"),
        NeedsLogin,
    )
)]
async fn test_outputs(
    State(state): State<DiagState>,
    headers: HeaderMap,
    body: Result<Json<OutputsBody>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let Json(body) = body?;
    admin(&state, &headers, move |state| {
        state.test.set_outputs(body.outputs).map_err(test_error)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// What to press on the simulator under test, on which lane.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = TestSimAction)]
struct SimBody {
    action: SimAction,
    /// Counting from 0.
    lane: usize,
}

/// Press something on the simulator under test
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/diagnostics/connector/sim",
    tag = "diagnostics",
    operation_id = "simulateInConnectorTest",
    extensions(("x-stability" = json!("experimental"))),
    request_body = SimBody,
    responses(
        (status = NO_CONTENT, description = "Pressed"),
        (status = BAD_REQUEST, description = "Not the expected JSON, or no such lane \
                                              (`bad_request`)"),
        (status = CONFLICT, description = "No test runs (`test_not_running`), or it is no \
                                           simulator (`unsupported`)"),
        NeedsLogin,
    )
)]
async fn test_sim(
    State(state): State<DiagState>,
    headers: HeaderMap,
    body: Result<Json<SimBody>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let Json(body) = body?;
    admin(&state, &headers, move |state| {
        state
            .test
            .simulate(body.action, body.lane)
            .map_err(test_error)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use std::net::{IpAddr, Ipv4Addr};

    use axum::http::{Method, StatusCode};
    use serde_json::{Value, json};
    use slotpilot_store::Database;
    use tempfile::TempDir;

    use super::*;
    use crate::test_support;

    use crate::app::tests::app;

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
        let test = ConnectorTest::new(
            app.links().clone(),
            std::sync::Arc::new(|_: &crate::connector::Device, _, _| {
                Err(slotpilot_cc_cockpitxp::due::OpenError::NoAnswer.into())
            }),
            crate::connector_test::TestTiming::default(),
        )
        .describing(describer())
        .on_connected({
            let app = app.clone();
            std::sync::Arc::new(move |device: &crate::connector::Device, info: &_| {
                app.remember_tested(device, info)
            })
        });
        Fixture {
            service: router(DiagState {
                auth,
                app: app.clone(),
                test,
                osrp: OsrpNetwork::default(),
                bluetooth: crate::osrp_ble::tests::fake(&std::sync::Arc::new(
                    slotpilot_cc_osrp::fake::FakeAir::default(),
                )),
                cu_bluetooth: crate::carrera_cu::tests::fake(&{
                    let radio =
                        std::sync::Arc::new(slotpilot_cc_carrera_cu::fake::FakeRadio::default());
                    radio.add(
                        "cu-1",
                        Some("C0:FF:EE:00:00:01"),
                        slotpilot_cc_carrera_cu::fake::FakeCu::default(),
                    );
                    radio
                }),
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
            test_support::call(&self.service, method, path, token, body).await
        }
    }

    #[tokio::test]
    async fn administrators_see_the_track_and_its_controller() {
        let f = fixture();
        let (status, json) = f
            .send(Some(&f.admin), Method::GET, "/api/diagnostics/track", None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["track"]["id"], "standard");
        let main = &json["devices"][0];
        assert_eq!(main["device"]["id"], "simulator");
        assert_eq!(main["device"]["kind"], "simulator");
        assert_eq!(main["io"], Value::Null);
        assert_eq!(json["power"], json!([true, true]));
        assert_eq!(json["can_switch"], false);
        assert!(main["clock_ms"].is_u64());
        assert_eq!(main["info"]["firmware"], Value::Null);
        assert_eq!(
            main["info"]["features"],
            json!({"lane_power": true, "halts": false, "start_lights": true, "own_start_lights": false, "sectors": true, "speed_trap": true,
                   "refuel_points": true, "chaos": true})
        );
    }

    #[tokio::test]
    async fn administrators_get_the_pins_a_device_named_when_last_seen() {
        let f = fixture();
        let (status, json) = f
            .send(
                Some(&f.admin),
                Method::GET,
                "/api/diagnostics/pins?track=standard",
                None,
            )
            .await;
        assert_eq!((status, json), (StatusCode::OK, Value::Null));
        let info = slotpilot_cc::ControllerInfo {
            device_id: Some("F00D".into()),
            pins: vec![slotpilot_cc::PinName {
                number: 49,
                label: "RELAY1".into(),
                output_label: None,
                input: false,
                output: true,
                pull_up: false,
                pull_down: false,
            }],
            ..slotpilot_cc::ControllerInfo::default()
        };
        f.app.remember_pins(&info, Some("standard"));
        for path in [
            "/api/diagnostics/pins?track=standard",
            "/api/diagnostics/pins?device=F00D",
            "/api/diagnostics/pins?track=other&device=F00D",
        ] {
            let (status, json) = f.send(Some(&f.admin), Method::GET, path, None).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(json["device_id"], "F00D", "{path}");
            assert_eq!(
                json["pins"],
                json!([{"number": 49, "label": "RELAY1", "input": false, "output": true}])
            );
            assert!(json["seen_at_s"].is_i64());
        }
        let (_, json) = f
            .send(
                Some(&f.admin),
                Method::GET,
                "/api/diagnostics/pins?device=BEEF",
                None,
            )
            .await;
        assert_eq!(json, Value::Null);
        let (status, _) = f
            .send(
                Some(&f.race_control),
                Method::GET,
                "/api/diagnostics/pins?track=standard",
                None,
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    /// An Arduino Due without outputs on `/dev/ttyDUE`; every other port
    /// leads to none.
    fn describer() -> crate::describe::Describer {
        use crate::connector::Device;
        use slotpilot_cc_cockpitxp::due::{OpenError, Unconnected, fake::FakeBoard};
        std::sync::Arc::new(|attach| match attach {
            Attach::Device(Device::CockpitXpDue(path)) => {
                let there = path == "/dev/ttyDUE";
                Box::new(Unconnected::new(path, move || {
                    if !there {
                        return Err(OpenError::NoAnswer);
                    }
                    let (board, state) = FakeBoard::new();
                    state.lock().unwrap().board = [0x0E, 0x0E];
                    Ok(board)
                }))
            }
            _ => Box::new(slotpilot_cc_sim::Unconnected),
        })
    }

    #[tokio::test]
    async fn administrators_read_the_pins_of_a_device_no_profile_connects() {
        use crate::openapi::assert_matches;
        let schema = |name: &str| json!({"$ref": format!("#/components/schemas/{name}")});
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let (status, host) = f
            .send(admin, Method::GET, "/api/diagnostics/host", None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_matches(schema("ServiceHost"), &host);
        assert_eq!(host["reads_pins"], json!(["cockpitxp_arduino_due"]));

        let path = "/api/diagnostics/pins";
        let due =
            |port: &str| json!({"connection": {"kind": "cockpitxp_arduino_due", "port": port}});
        assert_matches(schema("PinsRead"), &due("/dev/ttyDUE"));
        let (status, json) = f
            .send(admin, Method::POST, path, Some(due("/dev/ttyDUE")))
            .await;
        assert_eq!(status, StatusCode::OK, "{json}");
        assert_matches(schema("DevicePins"), &json);
        assert_eq!(json["device_id"], "cockpitxp-due:/dev/ttyDUE");
        assert_eq!(json["firmware"], "1.5");
        assert_eq!(json["pins"].as_array().unwrap().len(), 47);
        assert_eq!(json["pins"][2]["label"], "D8");
        assert_eq!(json["pins"][2]["output"], false);
        // Kept, so the editor finds them later on.
        let known = "/api/diagnostics/pins?device=cockpitxp-due:/dev/ttyDUE";
        let (_, known) = f.send(admin, Method::GET, known, None).await;
        assert_eq!(known["pins"], json["pins"]);

        let (status, problem) = f
            .send(admin, Method::POST, path, Some(due("/dev/ttyOTHER")))
            .await;
        assert_eq!(status, StatusCode::BAD_GATEWAY);
        assert_eq!(test_support::code_of(&problem), "device_not_read");
        assert_eq!(problem["reason"], "no_answer");
        assert_eq!(problem["detail"], "the controller does not answer");
    }

    #[tokio::test]
    async fn pins_are_not_read_when_a_connector_test_would_not_start() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let path = "/api/diagnostics/pins";
        let due = json!({"connection": {"kind": "cockpitxp_arduino_due", "port": "/dev/ttyDUE"}});
        for (token, expected) in [
            (None, StatusCode::UNAUTHORIZED),
            (Some(f.race_control.as_str()), StatusCode::FORBIDDEN),
        ] {
            let (status, _) = f.send(token, Method::POST, path, Some(due.clone())).await;
            assert_eq!(status, expected);
        }
        for (body, status, code) in [
            (
                json!({"connection": {"kind": "cockpitxp_arduino_due", "port": " "}}),
                StatusCode::BAD_REQUEST,
                "bad_request",
            ),
            (
                json!({"connection": {"kind": "nothing"}}),
                StatusCode::BAD_REQUEST,
                "bad_request",
            ),
            (
                json!({"connection": {"kind": "rpi_gpio"}}),
                StatusCode::CONFLICT,
                "unsupported",
            ),
            (
                json!({"connection": {"kind": "simulator"}}),
                StatusCode::CONFLICT,
                "unsupported",
            ),
        ] {
            let (answered, json) = f.send(admin, Method::POST, path, Some(body.clone())).await;
            assert_eq!(answered, status, "{body}");
            assert_eq!(test_support::code_of(&json), code, "{body}");
        }
        let test = "/api/diagnostics/connector";
        let start = json!({"connection": {"kind": "simulator"}, "lanes": 2});
        f.send(admin, Method::POST, test, Some(start)).await;
        let (status, json) = f.send(admin, Method::POST, path, Some(due.clone())).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&json), "test_running");
        f.send(admin, Method::DELETE, test, None).await;

        // Never while a run is under way.
        f.app
            .command(
                crate::protocol::ClientMessage::Start {
                    name: None,
                    anyway: false,
                },
                Some(Role::Admin),
            )
            .unwrap();
        let (status, json) = f.send(admin, Method::POST, path, Some(due)).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&json), "not_in_setup");
    }

    #[tokio::test]
    async fn the_pins_of_a_serial_device_are_found_by_its_port_without_a_saved_profile() {
        let f = fixture();
        let info = slotpilot_cc::ControllerInfo {
            device_id: Some("F00D".into()),
            pins: vec![slotpilot_cc::PinName {
                number: 4,
                label: "DI1".into(),
                output_label: None,
                input: true,
                output: false,
                pull_up: true,
                pull_down: false,
            }],
            ..slotpilot_cc::ControllerInfo::default()
        };
        // As the connector test does once it connected.
        f.app.remember_tested(
            &crate::connector::Device::Osrp("/dev/ttyTEST7".into()),
            &info,
        );
        for (path, device_id) in [
            (
                "/api/diagnostics/pins?port=/dev/ttyTEST7",
                Value::from("F00D"),
            ),
            // A saved profile whose device was never connected.
            (
                "/api/diagnostics/pins?port=/dev/ttyTEST7&track=standard&device=relays",
                Value::from("F00D"),
            ),
            ("/api/diagnostics/pins?port=/dev/ttyTEST8", Value::Null),
        ] {
            let (status, json) = f.send(Some(&f.admin), Method::GET, path, None).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert_eq!(json["device_id"], device_id, "{path}");
        }
    }

    #[tokio::test]
    async fn administrators_see_and_clear_how_long_passes_take_to_show() {
        let f = fixture();
        let (status, _) = f
            .send(
                Some(&f.race_control),
                Method::PUT,
                "/api/diagnostics/latency",
                Some(json!({"on": true})),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = f
            .send(
                Some(&f.admin),
                Method::PUT,
                "/api/diagnostics/latency",
                Some(json!({"on": true})),
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, json) = f
            .send(Some(&f.admin), Method::GET, "/api/diagnostics/track", None)
            .await;
        assert_eq!(json["latency_on"], true);
        let clock_ms = f.app.diagnostics().devices[0].clock_ms.unwrap();
        let at = slotpilot_core::Timestamp::from_millis(clock_ms);
        let mut updates = f.app.subscribe();
        f.app
            .main_event(slotpilot_cc::TrackEvent::Pass { lane: 0, at });
        let _snapshot = updates.try_recv().unwrap();
        let probe: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        let ack = json!({"type": "probe_ack", "id": probe["id"], "display": "tv"});
        f.app.handle(&ack.to_string(), None).unwrap();

        let (_, json) = f
            .send(Some(&f.admin), Method::GET, "/api/diagnostics/track", None)
            .await;
        assert_eq!(json["latency"][0]["display"], "tv");
        assert_eq!(json["latency"][0]["count"], 1);

        let (status, _) = f
            .send(
                Some(&f.race_control),
                Method::DELETE,
                "/api/diagnostics/latency",
                None,
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = f
            .send(
                Some(&f.admin),
                Method::DELETE,
                "/api/diagnostics/latency",
                None,
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, json) = f
            .send(Some(&f.admin), Method::GET, "/api/diagnostics/track", None)
            .await;
        assert_eq!(json["latency"], json!([]));
    }

    #[tokio::test]
    async fn wrong_requests_are_refused_as_problems() {
        let f = fixture();
        for (method, path, body) in [
            (
                Method::PUT,
                "/api/diagnostics/latency",
                Some(json!({"on": "yes"})),
            ),
            (Method::PUT, "/api/diagnostics/latency", Some(json!([]))),
            (Method::GET, "/api/diagnostics/connector?after=x", None),
        ] {
            let (status, json) = f.send(Some(&f.admin), method, path, body).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{path}");
            assert_eq!(json, test_support::problem_named("bad_request"), "{path}");
        }
    }

    #[tokio::test]
    async fn only_administrators_test_the_wiring() {
        let f = fixture();
        for (token, expected) in [
            (None, StatusCode::UNAUTHORIZED),
            (Some(f.race_control.as_str()), StatusCode::FORBIDDEN),
        ] {
            let (status, _) = f
                .send(token, Method::GET, "/api/diagnostics/track", None)
                .await;
            assert_eq!(status, expected);
            let body = json!({"lane": 0, "on": false});
            let (status, _) = f
                .send(
                    token,
                    Method::POST,
                    "/api/diagnostics/track/power",
                    Some(body),
                )
                .await;
            assert_eq!(status, expected);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn answers_match_the_specification() {
        use crate::openapi::assert_matches;
        let schema = |name: &str| json!({"$ref": format!("#/components/schemas/{name}")});
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let (_, track) = f
            .send(admin, Method::GET, "/api/diagnostics/track", None)
            .await;
        assert_matches(schema("Diagnostics"), &track);
        let start = json!({"connection": {"kind": "simulator"}, "lanes": 2});
        assert_matches(schema("ConnectorTestStart"), &start);
        let usb_box = json!({"connection": {"kind": "cockpitxp_usb_box"}});
        assert_matches(schema("ConnectorTestStart"), &usb_box);
        let (_, ports) = f
            .send(admin, Method::GET, "/api/diagnostics/ports", None)
            .await;
        assert_matches(
            json!({"type": "array", "items": schema("SerialPort")}),
            &ports,
        );
        let pico = SerialPortDto::of(&PortName {
            name: "/dev/ttyACM0".into(),
            usb: true,
            device: Some(serial::UsbDevice {
                vid: 0x2E8A,
                pid: 0x0009,
                manufacturer: Some("Raspberry Pi".into()),
                product: Some("Pico 2".into()),
                serial_number: None,
            }),
        });
        let pico = serde_json::to_value(pico).unwrap();
        assert_eq!(pico["device"]["vid"], 0x2E8A);
        assert_matches(schema("SerialPort"), &pico);
        let path = "/api/diagnostics/connector";
        f.send(admin, Method::POST, path, Some(start)).await;
        let press = json!({"action": "pass", "lane": 1});
        assert_matches(schema("TestSimAction"), &press);
        let sim = "/api/diagnostics/connector/sim";
        f.send(admin, Method::POST, sim, Some(press)).await;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            let (_, status) = f.send(admin, Method::GET, path, None).await;
            assert_matches(schema("TestStatus"), &status);
            let passed = status["entries"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry["kind"] == "pass");
            if passed {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "no pass: {status}");
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        f.send(admin, Method::DELETE, path, None).await;
    }

    #[tokio::test]
    async fn the_connector_test_shows_the_device_it_was_started_for() {
        use crate::openapi::assert_matches;
        let schema = |name: &str| json!({"$ref": format!("#/components/schemas/{name}")});
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let path = "/api/diagnostics/connector";
        let (_, json) = f.send(admin, Method::GET, path, None).await;
        assert_eq!(json["device"], Value::Null);
        // The connection under its old name is refused.
        let old = json!({"controller": {"kind": "simulator"}, "lanes": 2});
        let (status, _) = f.send(admin, Method::POST, path, Some(old)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let not_an_id = json!({"connection": {"kind": "simulator"}, "lanes": 2, "device": "Sim"});
        let (status, _) = f.send(admin, Method::POST, path, Some(not_an_id)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);

        let start = json!({"connection": {"kind": "simulator"}, "lanes": 2, "device": "sim"});
        assert_matches(schema("ConnectorTestStart"), &start);
        let (status, _) = f.send(admin, Method::POST, path, Some(start)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, json) = f.send(admin, Method::GET, path, None).await;
        assert_matches(schema("TestStatus"), &json);
        assert_eq!(json["device"], "sim");
        assert_eq!(json["kind"], "simulator");
        f.send(admin, Method::DELETE, path, None).await;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            let (_, json) = f.send(admin, Method::GET, path, None).await;
            if json["state"] == "stopped" {
                // The test over, it still says what it tested.
                assert_eq!(json["device"], "sim");
                break;
            }
            assert!(std::time::Instant::now() < deadline, "not stopped: {json}");
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }

        // Without a device, none is shown.
        let start = json!({"connection": {"kind": "simulator"}, "lanes": 2});
        let (status, _) = f.send(admin, Method::POST, path, Some(start)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, json) = f.send(admin, Method::GET, path, None).await;
        assert_eq!(json["device"], Value::Null);
        f.send(admin, Method::DELETE, path, None).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_connector_test_tells_the_connection_it_was_started_with() {
        use crate::openapi::assert_matches;
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let path = "/api/diagnostics/connector";
        let (_, json) = f.send(admin, Method::GET, path, None).await;
        assert_eq!(json["connection"], Value::Null);
        for connection in [
            json!({"kind": "simulator", "halts": true}),
            json!({"kind": "cockpitxp_arduino_due", "port": "COM3"}),
            json!({"kind": "cockpitxp_usb_box"}),
            json!({"kind": "cockpitxp_usb_box", "box_number": 7}),
            json!({"kind": "osrp_serial", "port": "COM3"}),
            json!({"kind": "osrp_tcp", "host": "192.168.1.20"}),
            json!({"kind": "osrp_tcp", "host": "192.168.1.20", "port": 7000}),
            json!({"kind": "osrp_tcp", "uid": "7C1F"}),
            json!({"kind": "osrp_ble", "uid": "7C1F"}),
            json!({"kind": "rpi_gpio"}),
            json!({"kind": "carrera_cu_serial", "port": "COM3"}),
            json!({"kind": "carrera_cu_ble"}),
            json!({"kind": "carrera_cu_ble", "address": "AA:BB"}),
            // As in a track profile, what is the default is missing.
            json!({"kind": "bepfe", "port": "COM3"}),
            json!({"kind": "bepfe", "port": "COM3", "relays": "classic",
                   "start_light": "four_reds_green"}),
        ] {
            let mut start = json!({"connection": connection});
            if connection["kind"] == "simulator" {
                start["lanes"] = json!(2);
            }
            let (status, _) = f.send(admin, Method::POST, path, Some(start)).await;
            assert_eq!(status, StatusCode::NO_CONTENT, "{connection}");
            let (_, json) = f.send(admin, Method::GET, path, None).await;
            assert_eq!(json["connection"], connection);
            assert_matches(json!({"$ref": "#/components/schemas/TestStatus"}), &json);
            // Stopped, unless it has failed already.
            f.send(admin, Method::DELETE, path, None).await;
        }
    }

    #[tokio::test]
    async fn administrators_test_the_simulator_as_a_connector() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let path = "/api/diagnostics/connector";
        let (status, json) = f.send(admin, Method::GET, path, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["state"], "idle");
        let start = json!({"connection": {"kind": "simulator"}, "lanes": 2});
        let (status, _) = f.send(admin, Method::POST, path, Some(start.clone())).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, json) = f.send(admin, Method::POST, path, Some(start)).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&json), "test_running");
        let press = json!({"action": "pass", "lane": 1});
        let (status, _) = f
            .send(
                admin,
                Method::POST,
                "/api/diagnostics/connector/sim",
                Some(press),
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, json) = f
            .send(
                admin,
                Method::PUT,
                "/api/diagnostics/connector/outputs",
                Some(json!({"outputs": null})),
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&json), "unsupported");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            let (_, json) = f
                .send(admin, Method::GET, &format!("{path}?after=1"), None)
                .await;
            let kinds: Vec<_> = json["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| entry["kind"].as_str().unwrap().to_owned())
                .collect();
            if kinds.contains(&"pass".to_owned()) {
                assert_eq!(kinds[0], "connected");
                break;
            }
            assert!(std::time::Instant::now() < deadline, "no pass: {kinds:?}");
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let (status, _) = f.send(admin, Method::DELETE, path, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_cockpitxp_usb_box_is_tested_by_its_box_number() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let path = "/api/diagnostics/connector";
        let start = json!({"connection": {"kind": "cockpitxp_usb_box", "box_number": 3}});
        let (status, _) = f.send(admin, Method::POST, path, Some(start)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            let (_, json) = f.send(admin, Method::GET, path, None).await;
            assert_eq!(json["kind"], "cockpitxp_usb_box");
            assert_eq!(json["box_number"], 3);
            assert_eq!(json["port"], Value::Null);
            assert_eq!(json["entries"][0]["kind"], "connecting");
            assert_eq!(json["entries"][0]["box_number"], 3);
            // The fixture's opener finds nothing.
            if json["state"] == "failed" {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "not failed: {json}");
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let zero = json!({"connection": {"kind": "cockpitxp_usb_box", "box_number": 0}});
        let (status, _) = f.send(admin, Method::POST, path, Some(zero)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        // Without a number: the only box plugged in.
        let any = json!({"connection": {"kind": "cockpitxp_usb_box"}});
        let (status, _) = f.send(admin, Method::POST, path, Some(any)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, json) = f.send(admin, Method::GET, path, None).await;
        assert_eq!(json["entries"][0]["controller"], "cockpitxp_usb_box");
        assert_eq!(json["entries"][0]["box_number"], Value::Null);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_connector_is_tested_by_its_old_kind_and_reported_by_the_new() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let path = "/api/diagnostics/connector";
        for (old, new) in [
            (
                json!({"kind": "legacy_usb_box", "box_number": 3}),
                "cockpitxp_usb_box",
            ),
            (
                json!({"kind": "legacy_arduino_due", "port": "/dev/ttyACM0"}),
                "cockpitxp_arduino_due",
            ),
        ] {
            let start = json!({"connection": old});
            crate::openapi::assert_matches(
                json!({"$ref": "#/components/schemas/ConnectorTestStart"}),
                &start,
            );
            let (status, _) = f.send(admin, Method::POST, path, Some(start)).await;
            assert_eq!(status, StatusCode::NO_CONTENT);
            let (_, json) = f.send(admin, Method::GET, path, None).await;
            assert_eq!(json["kind"], new);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_device_on_the_network_is_tested_by_its_address_or_uid() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let path = "/api/diagnostics/connector";
        let at = json!({"connection": {"kind": "osrp_tcp", "host": " 192.168.1.20 "}});
        let (status, _) = f.send(admin, Method::POST, path, Some(at)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, json) = f.send(admin, Method::GET, path, None).await;
        assert_eq!(json["kind"], "osrp_tcp");
        assert_eq!(json["port"], "192.168.1.20:7350");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while f.send(admin, Method::GET, path, None).await.1["state"] != "failed" {
            assert!(std::time::Instant::now() < deadline, "not failed");
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let by_uid = json!({"connection": {"kind": "osrp_tcp", "uid": "7c1f"}});
        let (status, _) = f.send(admin, Method::POST, path, Some(by_uid)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, json) = f.send(admin, Method::GET, path, None).await;
        assert_eq!(json["port"], "uid 7C1F");
        for wrong in [
            json!({"connection": {"kind": "osrp_tcp"}}),
            json!({"connection": {"kind": "osrp_tcp", "host": "a", "uid": "AB"}}),
            json!({"connection": {"kind": "osrp_tcp", "host": " "}}),
            json!({"connection": {"kind": "osrp_tcp", "host": "a", "port": 0}}),
            json!({"connection": {"kind": "osrp_tcp", "uid": "xyz"}}),
        ] {
            let (status, _) = f.send(admin, Method::POST, path, Some(wrong.clone())).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
        }
    }

    #[tokio::test]
    async fn administrators_search_for_bluetooth_devices_only_in_setup() {
        use crate::openapi::assert_matches;
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let path = "/api/diagnostics/ble";
        let (status, _) = f
            .send(Some(&f.race_control), Method::POST, path, None)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = f.send(admin, Method::POST, path, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let search = loop {
            let (status, json) = f.send(admin, Method::GET, path, None).await;
            assert_eq!(status, StatusCode::OK);
            if json["searching"] == false {
                break json;
            }
            assert!(std::time::Instant::now() < deadline, "still searching");
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        };
        assert_matches(json!({"$ref": "#/components/schemas/BleSearch"}), &search);
        assert_eq!(search["devices"], json!([]));

        // Never while a run is under way.
        f.app
            .command(
                crate::protocol::ClientMessage::Start {
                    name: None,
                    anyway: false,
                },
                Some(Role::Admin),
            )
            .unwrap();
        let (status, json) = f.send(admin, Method::POST, path, None).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&json), "not_in_setup");
    }

    #[tokio::test]
    async fn administrators_search_for_control_units_over_bluetooth() {
        use crate::openapi::assert_matches;
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let path = "/api/diagnostics/carrera-cu-ble";
        let (status, _) = f
            .send(Some(&f.race_control), Method::POST, path, None)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = f.send(admin, Method::POST, path, None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let search = loop {
            let (status, json) = f.send(admin, Method::GET, path, None).await;
            assert_eq!(status, StatusCode::OK);
            if json["searching"] == false {
                break json;
            }
            assert!(std::time::Instant::now() < deadline, "still searching");
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        };
        assert_matches(
            json!({"$ref": "#/components/schemas/CarreraCuSearch"}),
            &search,
        );
        assert_eq!(search["devices"][0]["address"], "C0:FF:EE:00:00:01");
        assert_eq!(search["error"], Value::Null);
        // Never while a run is under way.
        f.app
            .command(
                crate::protocol::ClientMessage::Start {
                    name: None,
                    anyway: false,
                },
                Some(Role::Admin),
            )
            .unwrap();
        let (status, json) = f.send(admin, Method::POST, path, None).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&json), "not_in_setup");
    }

    #[tokio::test]
    async fn a_device_over_bluetooth_is_tested_by_its_uid() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let path = "/api/diagnostics/connector";
        let by_uid = json!({"connection": {"kind": "osrp_ble", "uid": " 7c1f "}});
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/ConnectorTestStart"}),
            &by_uid,
        );
        let (status, _) = f.send(admin, Method::POST, path, Some(by_uid)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, json) = f.send(admin, Method::GET, path, None).await;
        assert_eq!(json["kind"], "osrp_ble");
        assert_eq!(json["port"], "uid 7C1F");
        f.send(admin, Method::DELETE, path, None).await;
        for wrong in [
            json!({"connection": {"kind": "osrp_ble"}}),
            json!({"connection": {"kind": "osrp_ble", "uid": ""}}),
            json!({"connection": {"kind": "osrp_ble", "uid": "xyz"}}),
        ] {
            let (status, _) = f.send(admin, Method::POST, path, Some(wrong.clone())).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
        }
    }

    #[tokio::test]
    async fn the_connector_test_takes_the_controller_as_a_track_profile_names_it() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let path = "/api/diagnostics/connector";
        let osrp = json!({
            "connection": {"kind": "osrp_serial", "port": "COM3"},
            "raw": true,
        });
        crate::openapi::assert_matches(
            json!({"$ref": "#/components/schemas/ConnectorTestStart"}),
            &osrp,
        );
        let (status, _) = f.send(admin, Method::POST, path, Some(osrp)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, json) = f.send(admin, Method::GET, path, None).await;
        assert_eq!(json["kind"], "osrp_serial");
        assert_eq!(json["raw"], true);
        f.send(admin, Method::DELETE, path, None).await;
        // The simulator plays what its options say, on lanes of its own.
        let sim = json!({"connection": {"kind": "simulator", "halts": true}, "lanes": 3});
        let (status, _) = f.send(admin, Method::POST, path, Some(sim)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, json) = f.send(admin, Method::GET, path, None).await;
        assert_eq!(json["lanes"], 3);
        f.send(admin, Method::DELETE, path, None).await;
        for wrong in [
            // The simulator needs lanes, nothing else takes them.
            json!({"connection": {"kind": "simulator"}}),
            json!({"connection": {"kind": "simulator"}, "lanes": 9}),
            json!({"connection": {"kind": "cockpitxp_usb_box"}, "lanes": 2}),
            // Checked as in a track profile.
            json!({"connection": {"kind": "osrp_serial", "port": "COM3", "watchdog_s": 1}}),
            json!({"connection": {"kind": "osrp_serial", "port": "COM3", "raw": true}}),
            json!({"connection": {"kind": "cockpitxp_usb_box"}, "kind": "cockpitxp_usb_box"}),
            json!({"kind": "osrp_serial", "port": "COM3"}),
        ] {
            let (status, _) = f.send(admin, Method::POST, path, Some(wrong.clone())).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
        }
    }

    #[test]
    fn usb_ports_come_first_and_numbers_in_order() {
        let mut ports: Vec<PortName> = [
            ("/dev/ttyS10", false),
            ("/dev/ttyS2", false),
            ("/dev/ttyACM0", true),
            ("COM3", false),
            ("COM7", true),
            ("/dev/ttyUSB1", true),
        ]
        .map(|(name, usb)| PortName {
            name: name.into(),
            usb,
            device: None,
        })
        .into();
        sort_ports(&mut ports);
        assert_eq!(
            ports
                .iter()
                .map(|port| port.name.as_str())
                .collect::<Vec<_>>(),
            [
                "/dev/ttyACM0",
                "/dev/ttyUSB1",
                "COM7",
                "/dev/ttyS2",
                "/dev/ttyS10",
                "COM3"
            ]
        );
    }

    #[test]
    fn stable_links_follow_their_ports_once_these_are_sorted() {
        let ports: Vec<PortName> = [
            ("/dev/ttyS0", false),
            ("/dev/ttyACM1", true),
            ("/dev/ttyACM0", true),
        ]
        .map(|(name, usb)| PortName {
            name: name.into(),
            usb,
            device: None,
        })
        .into();
        let by_id = |name: &str, target: &str| (format!("/dev/serial/by-id/{name}"), target.into());
        let links = [
            by_id("usb-B_2-if00", "/dev/ttyACM1"),
            by_id("usb-A_1-if00", "/dev/ttyACM0"),
        ];
        let listed = listed_ports(ports, &links);
        assert_eq!(
            listed
                .iter()
                .map(|port| (port.name.as_str(), port.usb))
                .collect::<Vec<_>>(),
            [
                ("/dev/ttyACM0", true),
                ("/dev/serial/by-id/usb-A_1-if00", true),
                ("/dev/ttyACM1", true),
                ("/dev/serial/by-id/usb-B_2-if00", true),
                ("/dev/ttyS0", false),
            ]
        );
    }

    #[tokio::test]
    async fn only_administrators_test_connectors() {
        let f = fixture();
        let staff = Some(f.race_control.as_str());
        for (method, path) in [
            (Method::GET, "/api/diagnostics/ports"),
            (Method::GET, "/api/diagnostics/host"),
            (Method::GET, "/api/diagnostics/connector"),
            (Method::DELETE, "/api/diagnostics/connector"),
        ] {
            let (status, _) = f.send(staff, method, path, None).await;
            assert_eq!(status, StatusCode::FORBIDDEN);
        }
        let start = json!({"connection": {"kind": "simulator"}, "lanes": 2});
        let (status, _) = f
            .send(
                staff,
                Method::POST,
                "/api/diagnostics/connector",
                Some(start),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn only_the_lamps_of_a_connected_led_light_can_be_tested() {
        let f = fixture();
        let path = "/api/diagnostics/track/lights";
        let lamp = |device: &str, lamp: &str| Some(json!({"device": device, "lamp": lamp}));
        let (status, _) = f
            .send(
                Some(&f.race_control),
                Method::POST,
                path,
                lamp("simulator", "red_1"),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let admin = Some(f.admin.as_str());
        let (status, json) = f
            .send(admin, Method::POST, path, lamp("simulator", "red_1"))
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&json), "unsupported");
        let (status, _) = f
            .send(admin, Method::POST, path, lamp("simulator", "red_6"))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        // No connector test of its own.
        let start = json!({"connection": {"kind": "adalight", "port": "COM3"}});
        let (status, json) = f
            .send(
                admin,
                Method::POST,
                "/api/diagnostics/connector",
                Some(start),
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&json), "unsupported");
    }

    #[tokio::test]
    async fn a_lane_without_relay_cannot_be_switched() {
        let f = fixture();
        let (status, json) = f
            .send(
                Some(&f.admin),
                Method::POST,
                "/api/diagnostics/track/power",
                Some(json!({"lane": 0, "on": false})),
            )
            .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(test_support::code_of(&json), "no_relay");
        let (status, json) = f
            .send(
                Some(&f.admin),
                Method::POST,
                "/api/diagnostics/track/power",
                Some(json!({"lane": 7, "on": false})),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(test_support::code_of(&json), "unknown_lane");
    }
}
