//! The JSON HTTP API under `/api/diagnostics` for the administrators'
//! pages that test the wiring: the inputs and outputs of the controller
//! the chosen track profile names, and its relays switched by hand in
//! setup; and the connector test ([`ConnectorTest`]). `ui/src/lib/api.ts`
//! mirrors it.

use axum::Json;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware;
use serde::{Deserialize, Serialize};
use slotpilot_store::{OSRP_TCP_PORT, OsrpTarget, Role};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::api::{ApiError, ApiResult, ErrorCode, credential, same_origin_only};
use crate::app::{App, Diagnostics, KnownPinsDto, PowerTestError};
use crate::auth::Auth;
use crate::connector::{Device, OsrpBluetooth, OsrpNetwork};
use crate::connector_test::{ConnectorTest, SimAction, TestError, TestSpec, TestStatus};
use crate::openapi::NeedsLogin;
use crate::osrp_ble::SearchDto;

#[derive(Clone)]
pub struct DiagState {
    pub auth: Auth,
    pub app: App,
    pub test: ConnectorTest,
    pub osrp: OsrpNetwork,
    pub bluetooth: OsrpBluetooth,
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
        .routes(routes!(ports))
        .routes(routes!(osrp_devices))
        .routes(routes!(ble_search, ble_search_start))
        .routes(routes!(known_pins))
        .routes(routes!(switch_latency, clear_latency))
        .routes(routes!(test_status, test_start, test_stop))
        .routes(routes!(test_raw))
        .routes(routes!(test_outputs))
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
    admin(&state, &headers, |state| Ok(Json(state.app.diagnostics()))).await
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct PinsQuery {
    /// A track profile's id: the device it connected to last.
    track: Option<String>,
    /// A device's own id, e.g. an OSRP device's uid; before `track`.
    device: Option<String>,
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
        Ok(Json(state.app.known_pins(
            query.track.as_deref(),
            query.device.as_deref(),
        )))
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

/// Serial ports
///
/// The serial ports of the service machine, to choose one for a test; USB
/// ports first.
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/diagnostics/ports",
    tag = "diagnostics",
    operation_id = "listSerialPorts",
    extensions(("x-stability" = json!("experimental"))),
    responses((status = OK, description = "The ports", body = Vec<String>), NeedsLogin)
)]
async fn ports(State(state): State<DiagState>, headers: HeaderMap) -> ApiResult<Json<Vec<String>>> {
    admin(&state, &headers, |_| {
        let mut ports = slotpilot_cc_legacy::due::available_ports();
        sort_ports(&mut ports);
        Ok(Json(ports))
    })
    .await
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
/// advertised names, the uid of each that answered and whether connecting
/// worked; `searching` while one runs.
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
/// Scans for a few seconds for devices offering the OSRP service and
/// learns each one's uid from its scan response, or else by connecting and
/// asking `INFO`, which disturbs no race; a device the service is connected
/// to is left alone. `GET` tells how it goes. Not while a run is under
/// way.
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

/// Sorts ports as people look for them: USB ports first, where a board
/// is plugged in, and numbers in their order (`ttyS2` before `ttyS10`).
fn sort_ports(ports: &mut [String]) {
    fn key(port: &str) -> (bool, String, u64) {
        let usb = ["USB", "ACM", "usbmodem", "usbserial"]
            .iter()
            .any(|marker| port.contains(marker));
        let digits = port.len() - port.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let (stem, number) = port.split_at(port.len() - digits);
        (!usb, stem.to_owned(), number.parse().unwrap_or(0))
    }
    ports.sort_by_cached_key(|port| key(port));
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

/// The level at which inputs are active.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = ActiveLevel)]
enum LevelBody {
    Low,
    High,
}

/// The connector to test, as a page sends it: its settings, the inputs of
/// the lanes' sensors and of chaos buttons, and whether raw bytes are
/// logged.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = ConnectorTestStart)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum StartBody {
    Simulator {
        lanes: usize,
        #[serde(default)]
        raw: bool,
    },
    LegacyArduinoDue {
        port: String,
        #[serde(default)]
        sensors: Vec<u8>,
        #[serde(default)]
        chaos: Vec<u8>,
        active: LevelBody,
        #[serde(default)]
        raw: bool,
    },
    /// At `host` (with `port`, default 7350) or found by its `uid`.
    OsrpTcp {
        #[serde(default)]
        host: Option<String>,
        #[serde(default)]
        port: Option<u16>,
        #[serde(default)]
        uid: Option<String>,
        #[serde(default)]
        sensors: Vec<u8>,
        #[serde(default)]
        chaos: Vec<u8>,
        active: LevelBody,
        #[serde(default)]
        raw: bool,
    },
    /// Over Bluetooth LE, found by its `uid`.
    OsrpBle {
        uid: String,
        #[serde(default)]
        sensors: Vec<u8>,
        #[serde(default)]
        chaos: Vec<u8>,
        active: LevelBody,
        #[serde(default)]
        raw: bool,
    },
    OsrpSerial {
        port: String,
        #[serde(default)]
        sensors: Vec<u8>,
        #[serde(default)]
        chaos: Vec<u8>,
        active: LevelBody,
        #[serde(default)]
        raw: bool,
    },
    LegacyUsbBox {
        /// Missing: the only box plugged in.
        #[serde(default)]
        box_number: Option<u8>,
        #[serde(default)]
        sensors: Vec<u8>,
        #[serde(default)]
        chaos: Vec<u8>,
        active: LevelBody,
        #[serde(default)]
        raw: bool,
    },
}

impl LevelBody {
    fn level(self) -> slotpilot_cc_wiring::Level {
        match self {
            LevelBody::Low => slotpilot_cc_wiring::Level::Low,
            LevelBody::High => slotpilot_cc_wiring::Level::High,
        }
    }
}

fn test_error(error: TestError) -> ApiError {
    ApiError::Code(match error {
        TestError::Running => ErrorCode::TestRunning,
        TestError::NotRunning => ErrorCode::TestNotRunning,
        TestError::Unsupported => ErrorCode::Unsupported,
        TestError::Invalid => ErrorCode::BadRequest,
    })
}

/// Start a connector test
///
/// Only in setup, since a test of a controller takes the service's
/// connection until it ends.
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
        (status = CONFLICT, description = "Not in setup (`not_in_setup`), or a test runs \
                                           (`test_running`)"),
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
        let (spec, raw) = match body {
            StartBody::Simulator { lanes, raw } => (TestSpec::Simulator { lanes }, raw),
            StartBody::LegacyArduinoDue {
                port,
                sensors,
                chaos,
                active,
                raw,
            } => (
                TestSpec::Legacy {
                    device: Device::Serial(port),
                    sensors,
                    chaos,
                    active: active.level(),
                },
                raw,
            ),
            StartBody::OsrpTcp {
                host,
                port,
                uid,
                sensors,
                chaos,
                active,
                raw,
            } => {
                let target = match (
                    host.as_deref().map(str::trim),
                    uid.as_deref().map(str::trim),
                ) {
                    (Some(host), None) if !host.is_empty() && port != Some(0) => {
                        OsrpTarget::Address {
                            host: host.to_owned(),
                            port: port.unwrap_or(OSRP_TCP_PORT),
                        }
                    }
                    (None, Some(uid))
                        if !uid.is_empty() && uid.chars().all(|c| c.is_ascii_hexdigit()) =>
                    {
                        OsrpTarget::Uid(uid.to_ascii_uppercase())
                    }
                    _ => return Err(ApiError::Code(ErrorCode::BadRequest)),
                };
                (
                    TestSpec::Legacy {
                        device: Device::OsrpTcp(target),
                        sensors,
                        chaos,
                        active: active.level(),
                    },
                    raw,
                )
            }
            StartBody::OsrpBle {
                uid,
                sensors,
                chaos,
                active,
                raw,
            } => {
                let uid = uid.trim();
                if uid.is_empty() || uid.len() > 32 || !uid.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Err(ApiError::Code(ErrorCode::BadRequest));
                }
                (
                    TestSpec::Legacy {
                        device: Device::OsrpBle(uid.to_ascii_uppercase()),
                        sensors,
                        chaos,
                        active: active.level(),
                    },
                    raw,
                )
            }
            StartBody::OsrpSerial {
                port,
                sensors,
                chaos,
                active,
                raw,
            } => (
                TestSpec::Legacy {
                    device: Device::Osrp(port),
                    sensors,
                    chaos,
                    active: active.level(),
                },
                raw,
            ),
            StartBody::LegacyUsbBox {
                box_number,
                sensors,
                chaos,
                active,
                raw,
            } => (
                TestSpec::Legacy {
                    device: Device::UsbBox(box_number),
                    sensors,
                    chaos,
                    active: active.level(),
                },
                raw,
            ),
        };
        state.test.start(spec, raw).map_err(test_error)?;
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

    use axum::body::Body;
    use axum::extract::Request;
    use axum::http::{Method, StatusCode, header};
    use serde_json::{Value, json};
    use slotpilot_store::Database;
    use tempfile::TempDir;
    use tower::ServiceExt;

    use super::*;
    use crate::api::SESSION_COOKIE;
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
            app.link().clone(),
            std::sync::Arc::new(|_: &Device, _, _| {
                Err(slotpilot_cc_legacy::due::OpenError::NoAnswer.into())
            }),
            crate::connector_test::TestTiming::default(),
        );
        Fixture {
            service: router(DiagState {
                auth,
                app: app.clone(),
                test,
                osrp: OsrpNetwork::default(),
                bluetooth: crate::osrp_ble::tests::fake(&std::sync::Arc::new(
                    slotpilot_cc_osrp::fake::FakeAir::default(),
                )),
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
    }

    #[tokio::test]
    async fn administrators_see_the_track_and_its_controller() {
        let f = fixture();
        let (status, json) = f
            .send(Some(&f.admin), Method::GET, "/api/diagnostics/track", None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["track"]["id"], "standard");
        assert_eq!(json["controller"]["kind"], "simulator");
        assert_eq!(json["io"], Value::Null);
        assert_eq!(json["power"], json!([true, true]));
        assert_eq!(json["can_switch"], false);
        assert!(json["clock_ms"].is_u64());
        assert_eq!(json["info"]["firmware"], Value::Null);
        assert_eq!(
            json["info"]["features"],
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
        let clock_ms = f.app.diagnostics().clock_ms.unwrap();
        let at = slotpilot_core::Timestamp::from_millis(clock_ms);
        let mut updates = f.app.subscribe();
        f.app
            .track_event(slotpilot_cc::TrackEvent::Pass { lane: 0, at });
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
    async fn wrong_requests_are_refused_with_the_error_body() {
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
            assert_eq!(json, json!({"error": "bad_request"}), "{path}");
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
        let start = json!({"kind": "simulator", "lanes": 2});
        assert_matches(schema("ConnectorTestStart"), &start);
        let usb_box = json!({"kind": "legacy_usb_box", "sensors": [1], "active": "low"});
        assert_matches(schema("ConnectorTestStart"), &usb_box);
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
    async fn administrators_test_the_simulator_as_a_connector() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let path = "/api/diagnostics/connector";
        let (status, json) = f.send(admin, Method::GET, path, None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["state"], "idle");
        let start = json!({"kind": "simulator", "lanes": 2});
        let (status, _) = f.send(admin, Method::POST, path, Some(start.clone())).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (status, json) = f.send(admin, Method::POST, path, Some(start)).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(json["error"], "test_running");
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
        assert_eq!(json["error"], "unsupported");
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
    async fn a_usb_box_is_tested_by_its_box_number() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let path = "/api/diagnostics/connector";
        let start = json!({
            "kind": "legacy_usb_box", "box_number": 3, "sensors": [1, 2], "active": "low"
        });
        let (status, _) = f.send(admin, Method::POST, path, Some(start)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            let (_, json) = f.send(admin, Method::GET, path, None).await;
            assert_eq!(json["kind"], "legacy_usb_box");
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
        let zero = json!({"kind": "legacy_usb_box", "box_number": 0, "active": "low"});
        let (status, _) = f.send(admin, Method::POST, path, Some(zero)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        // Without a number: the only box plugged in.
        let any = json!({"kind": "legacy_usb_box", "sensors": [1], "active": "low"});
        let (status, _) = f.send(admin, Method::POST, path, Some(any)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, json) = f.send(admin, Method::GET, path, None).await;
        assert_eq!(json["entries"][0]["controller"], "legacy_usb_box");
        assert_eq!(json["entries"][0]["box_number"], Value::Null);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_device_on_the_network_is_tested_by_its_address_or_uid() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let path = "/api/diagnostics/connector";
        let at = json!({
            "kind": "osrp_tcp", "host": " 192.168.1.20 ", "sensors": [1], "active": "low"
        });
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
        let by_uid = json!({"kind": "osrp_tcp", "uid": "7c1f", "active": "low"});
        let (status, _) = f.send(admin, Method::POST, path, Some(by_uid)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, json) = f.send(admin, Method::GET, path, None).await;
        assert_eq!(json["port"], "uid 7C1F");
        for wrong in [
            json!({"kind": "osrp_tcp", "active": "low"}),
            json!({"kind": "osrp_tcp", "host": "a", "uid": "AB", "active": "low"}),
            json!({"kind": "osrp_tcp", "host": " ", "active": "low"}),
            json!({"kind": "osrp_tcp", "host": "a", "port": 0, "active": "low"}),
            json!({"kind": "osrp_tcp", "uid": "xyz", "active": "low"}),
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
            .command(crate::protocol::ClientMessage::Start, Some(Role::Admin))
            .unwrap();
        let (status, json) = f.send(admin, Method::POST, path, None).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(json["error"], "not_in_setup");
    }

    #[tokio::test]
    async fn a_device_over_bluetooth_is_tested_by_its_uid() {
        let f = fixture();
        let admin = Some(f.admin.as_str());
        let path = "/api/diagnostics/connector";
        let by_uid = json!({"kind": "osrp_ble", "uid": " 7c1f ", "sensors": [1], "active": "low"});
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
            json!({"kind": "osrp_ble", "active": "low"}),
            json!({"kind": "osrp_ble", "uid": "", "active": "low"}),
            json!({"kind": "osrp_ble", "uid": "xyz", "active": "low"}),
        ] {
            let (status, _) = f.send(admin, Method::POST, path, Some(wrong.clone())).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
        }
    }

    #[test]
    fn usb_ports_come_first_and_numbers_in_order() {
        let mut ports: Vec<String> = [
            "/dev/ttyS10",
            "/dev/ttyS2",
            "/dev/ttyACM0",
            "COM3",
            "/dev/ttyUSB1",
        ]
        .map(String::from)
        .into();
        sort_ports(&mut ports);
        assert_eq!(
            ports,
            [
                "/dev/ttyACM0",
                "/dev/ttyUSB1",
                "/dev/ttyS2",
                "/dev/ttyS10",
                "COM3"
            ]
        );
    }

    #[tokio::test]
    async fn only_administrators_test_connectors() {
        let f = fixture();
        let staff = Some(f.race_control.as_str());
        for (method, path) in [
            (Method::GET, "/api/diagnostics/ports"),
            (Method::GET, "/api/diagnostics/connector"),
            (Method::DELETE, "/api/diagnostics/connector"),
        ] {
            let (status, _) = f.send(staff, method, path, None).await;
            assert_eq!(status, StatusCode::FORBIDDEN);
        }
        let start = json!({"kind": "simulator", "lanes": 2});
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
        assert_eq!(json["error"], "no_relay");
        let (status, json) = f
            .send(
                Some(&f.admin),
                Method::POST,
                "/api/diagnostics/track/power",
                Some(json!({"lane": 7, "on": false})),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(json["error"], "unknown_lane");
    }
}
