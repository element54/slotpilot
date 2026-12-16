//! The JSON HTTP API under `/api/`: setup of the first administrator, login
//! and logout, and user management. `ui/src/lib/api.ts` mirrors it.
//!
//! A login is a session cookie, or for programs an API token in an
//! `Authorization: Bearer` header (`credential`). Requests that change
//! something are refused when the browser says they come from another site,
//! unless they carry an API token, which no foreign page can send without
//! knowing it.

use std::net::SocketAddr;
use std::time::Duration;

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{ConnectInfo, Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use slotpilot_store::{DbError, Role, User};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::auth::{Auth, AuthError, Login, Status, is_api_token};
use crate::openapi::{NeedsLogin, OtherSite};

/// The cookie that carries the session token.
pub const SESSION_COOKIE: &str = "slotpilot_session";

pub fn router(auth: Auth) -> OpenApiRouter {
    routes()
        .layer(middleware::from_fn(same_origin_only))
        .with_state(auth)
}

/// The routes, described, without their state.
pub(crate) fn routes() -> OpenApiRouter<Auth> {
    OpenApiRouter::new()
        .routes(routes!(me))
        .routes(routes!(change_password))
        .routes(routes!(setup))
        .routes(routes!(login))
        .routes(routes!(logout))
        .routes(routes!(users, create_user))
        .routes(routes!(delete_user))
        .routes(routes!(set_role))
        .routes(routes!(set_password))
        .routes(routes!(settings, set_settings))
}

/// The session token from the request's cookies, if any.
pub fn session_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|cookies| cookies.split(';'))
        .filter_map(|cookie| cookie.trim().split_once('='))
        .find(|(name, _)| *name == SESSION_COOKIE)
        .map(|(_, value)| value.to_owned())
}

/// The token of an `Authorization: Bearer` header, if the request has one.
pub fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?.trim();
    let (scheme, token) = value.split_once(' ')?;
    scheme
        .eq_ignore_ascii_case("bearer")
        .then(|| token.trim().to_owned())
}

/// The request's credential for `Auth`: the API token of an
/// `Authorization: Bearer` header if it has one, else the session token of
/// its login cookie. A bearer header wins: the cookie does not count then,
/// even if the header holds no valid token, so a program learns that its
/// token failed. Only API tokens go as bearer, and only session tokens in
/// the cookie.
pub fn credential(headers: &HeaderMap) -> Option<String> {
    match bearer_token(headers) {
        Some(token) if is_api_token(&token) => Some(token),
        // No login, whatever the cookie says.
        Some(_) => Some(String::new()),
        None => session_token(headers).filter(|token| !is_api_token(token)),
    }
}

/// The credential a WebSocket's upgrade request brings for its commands:
/// an API token from anywhere, the login cookie only from a page of this
/// service (a foreign page's browser would send the cookie too).
pub fn websocket_credential(headers: &HeaderMap) -> Option<String> {
    (bearer_token(headers).is_some() || same_origin(headers))
        .then(|| credential(headers))
        .flatten()
}

/// Whether race control open to everyone without a login counts for the
/// commands of a WebSocket: for programs (an `Authorization` header, even
/// one that fails) and pages of this service, never for a page of another
/// site, which could otherwise command the race from any browser that
/// opens it.
pub fn websocket_open_counts(headers: &HeaderMap) -> bool {
    bearer_token(headers).is_some() || same_origin(headers)
}

/// Whether the request comes from a page of this service: the browser's
/// `Origin`, if it sent one, names the host the request went to.
pub fn same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok());
    let origin_host = origin.to_str().ok().and_then(|origin| {
        origin
            .strip_prefix("http://")
            .or_else(|| origin.strip_prefix("https://"))
    });
    matches!((origin_host, host), (Some(a), Some(b)) if a.eq_ignore_ascii_case(b))
}

/// Refuses requests that change something from pages of other sites, but
/// not those with an API token: a foreign page cannot send one without
/// knowing it (unlike the cookie, which its browser would add).
pub(crate) async fn same_origin_only(request: Request, next: Next) -> Response {
    let reading = matches!(*request.method(), Method::GET | Method::HEAD);
    let program = bearer_token(request.headers()).is_some();
    if !reading && !program && !same_origin(request.headers()) {
        return ApiError::Code(ErrorCode::Forbidden).into_response();
    }
    next.run(request).await
}

fn session_cookie(token: &str, max_age_s: u64) -> HeaderValue {
    // No `Secure`: the service runs on plain HTTP in the local network.
    HeaderValue::from_str(&format!(
        "{SESSION_COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={max_age_s}"
    ))
    .expect("token and numbers are valid header text")
}

/// A user account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = User)]
pub struct UserDto {
    pub id: i64,
    pub name: String,
    pub role: Role,
}

impl From<User> for UserDto {
    fn from(user: User) -> Self {
        Self {
            id: user.id,
            name: user.name,
            role: user.role,
        }
    }
}

/// The API token a program sent, as `GET /api/me` names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = TokenIdentity)]
pub struct TokenIdentity {
    pub id: i64,
    pub name: String,
    pub role: Role,
}

/// Where the browser stands: `GET /api/me`, and the answer to setup and
/// login.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Me {
    /// No user exists yet: create the first administrator.
    Setup,
    /// Nobody is logged in.
    LoggedOut {
        /// Race control is open to everyone without a login: this browser
        /// has race control's rights without logging in.
        open_race_control: bool,
    },
    /// A user is logged in.
    LoggedIn { user: UserDto },
    /// A program sent an API token.
    Token { token: TokenIdentity },
}

/// A user's name and password.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct Credentials {
    name: String,
    password: String,
}

/// A user to create.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct NewUser {
    name: String,
    password: String,
    role: Role,
}

/// The new role of a user.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct RoleChange {
    role: Role,
}

/// One's own password, changed.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct PasswordChange {
    current_password: String,
    new_password: String,
}

/// Service settings for administrators: `GET` and `PUT /api/settings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = LoginSettings)]
struct SettingsDto {
    /// How long a new login lasts, in hours: 1 to 720 (30 days).
    #[schema(minimum = 1, maximum = 720)]
    session_lifetime_h: u64,
    /// Race control open to everyone without a login: whoever reaches the
    /// service (every device in the network, programs without a token)
    /// has race control's rights, over HTTP and the WebSocket; the admin
    /// area stays closed and a login keeps its own role. Off if missing.
    #[serde(default)]
    #[schema(default = false)]
    open_race_control: bool,
}

/// A new password for a user.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct PasswordSet {
    password: String,
}

/// Defines `ErrorCode` with the HTTP status of each code and what it
/// means (its doc comment, also put into the API specification).
macro_rules! error_codes {
    ($($(#[doc = $doc:literal])+ $code:ident = $status:ident,)+) => {
        /// Why a request was refused, as `{"error": code}`.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub(crate) enum ErrorCode {
            $($(#[doc = $doc])+ $code,)+
        }

        impl ErrorCode {
            /// Every code, in the order defined.
            pub(crate) const ALL: &[ErrorCode] = &[$(ErrorCode::$code),+];

            pub(crate) fn status(self) -> StatusCode {
                match self {
                    $(ErrorCode::$code => StatusCode::$status,)+
                }
            }

            /// What the code means: its doc comment.
            pub(crate) fn meaning(self) -> String {
                let lines: &[&str] = match self {
                    $(ErrorCode::$code => &[$($doc),+],)+
                };
                lines.iter().map(|line| line.trim()).collect::<Vec<_>>().join(" ")
            }
        }
    };
}

error_codes! {
    /// The request is not as expected: its body (e.g. not the expected
    /// JSON), a path or a query parameter.
    BadRequest = BAD_REQUEST,
    /// No valid login.
    Unauthorized = UNAUTHORIZED,
    /// The role may not do this, or the request comes from another site.
    Forbidden = FORBIDDEN,
    /// The first administrator exists already.
    SetupDone = CONFLICT,
    /// Wrong user name or password.
    WrongCredentials = UNAUTHORIZED,
    /// Too many failed logins; `retry_after_s` says when to try again.
    TooManyAttempts = TOO_MANY_REQUESTS,
    /// The name of a user or API token must not be empty, longer than 40
    /// characters or hold control characters.
    InvalidName = BAD_REQUEST,
    /// The password is shorter than allowed.
    PasswordTooShort = BAD_REQUEST,
    /// The password is longer than allowed.
    PasswordTooLong = BAD_REQUEST,
    /// A user of this name exists already.
    NameTaken = CONFLICT,
    /// No user with that id.
    UnknownUser = NOT_FOUND,
    /// The last administrator cannot be deleted or demoted.
    LastAdmin = CONFLICT,
    /// Administrators cannot delete their own account.
    OwnAccount = CONFLICT,
    /// A login must last from 1 hour to 30 days, in whole hours.
    InvalidLifetime = BAD_REQUEST,
    /// Only a user's login may do this, not an API token.
    LoginOnly = FORBIDDEN,
    /// An API token expires after 1 to 3650 days, or never.
    InvalidExpiry = BAD_REQUEST,
    /// No API token with that id.
    UnknownToken = NOT_FOUND,
    /// A web address must be `http://` or `https://`, a host and maybe a
    /// port, nothing else; at most 32.
    InvalidOrigin = BAD_REQUEST,
    /// An address for displays must be `http://` or `https://`, a host and
    /// maybe a port, nothing else.
    InvalidDisplayAddress = BAD_REQUEST,
    /// No driver with that id.
    UnknownDriver = NOT_FOUND,
    /// No car with that id.
    UnknownCar = NOT_FOUND,
    /// No team with that id.
    UnknownTeam = NOT_FOUND,
    /// A driver is listed twice in a team or on a lane.
    DriverTwice = BAD_REQUEST,
    /// A name must not be empty.
    EmptyName = BAD_REQUEST,
    /// A short name has exactly 3 characters, without spaces.
    InvalidShortName = BAD_REQUEST,
    /// A car's scale is 1:1 to 1:1000.
    InvalidScale = BAD_REQUEST,
    /// Photos must be JPEG, PNG, WebP or SVG.
    UnsupportedPhoto = UNSUPPORTED_MEDIA_TYPE,
    /// An SVG image the service cannot read as SVG or make safe: not
    /// well-formed XML, no `svg` drawing, or a document type that declares
    /// entities.
    InvalidSvg = UNSUPPORTED_MEDIA_TYPE,
    /// The photo is larger than the service accepts.
    PhotoTooLarge = PAYLOAD_TOO_LARGE,
    /// Winner melodies must be MP3, Ogg or WAV files.
    UnsupportedMelody = UNSUPPORTED_MEDIA_TYPE,
    /// The melody is larger than the service accepts (2 MiB).
    MelodyTooLarge = PAYLOAD_TOO_LARGE,
    /// No image of the slide show with that number.
    UnknownSlideImage = NOT_FOUND,
    /// The slide show has as many own images as it may (50).
    TooManySlideImages = CONFLICT,
    /// Slide show settings with a kind of slide twice or a time out of
    /// range.
    InvalidSlideshow = BAD_REQUEST,
    /// No track or race profile with that id.
    UnknownProfile = NOT_FOUND,
    /// The profile breaks a rule of its file format.
    InvalidProfile = BAD_REQUEST,
    /// The chosen profile cannot be deleted.
    ProfileInUse = CONFLICT,
    /// The last track or race profile cannot be deleted.
    LastProfile = CONFLICT,
    /// A name is longer than allowed.
    NameTooLong = BAD_REQUEST,
    /// No view preset with that slug.
    UnknownPreset = NOT_FOUND,
    /// A voice that cannot speak the language it was chosen for.
    UnknownVoice = NOT_FOUND,
    /// No saved result with that id.
    UnknownResult = NOT_FOUND,
    /// No race series with that id.
    UnknownSeries = NOT_FOUND,
    /// The series has no round with that id.
    UnknownRound = NOT_FOUND,
    /// No saved points scheme with that id.
    UnknownScheme = NOT_FOUND,
    /// The series is closed: open it again to change it.
    SeriesClosed = CONFLICT,
    /// Practice, a heat or a mini race counts for no series.
    NotCountable = CONFLICT,
    /// A race with teams in a driver series, or one not of saved teams in
    /// a team series.
    WrongEntrants = CONFLICT,
    /// A points scheme gives points for at most 100 places, at most 10000
    /// points each, bonuses too.
    InvalidScheme = BAD_REQUEST,
    /// A series drops at most 100 results, and a round's date is
    /// `YYYY-MM-DD`.
    InvalidSeries = BAD_REQUEST,
    /// No race evening with that id.
    UnknownEvening = NOT_FOUND,
    /// No evening template with that id.
    UnknownEveningTemplate = NOT_FOUND,
    /// The evening has no section with that index.
    UnknownSection = NOT_FOUND,
    /// Another race evening is open: finish it first.
    EveningOpen = CONFLICT,
    /// The race evening is finished.
    EveningFinished = CONFLICT,
    /// A run of the race evening is under way.
    EveningRunUnderWay = CONFLICT,
    /// An evening has 1 to 40 sections, each with a race profile.
    InvalidEvening = BAD_REQUEST,
    /// Not a valid `slotpilot.result` file.
    InvalidResultFile = BAD_REQUEST,
    /// Nothing runs: no live result.
    NoRun = NOT_FOUND,
    /// The text to speak is longer than the service accepts.
    TextTooLong = BAD_REQUEST,
    /// No speech engine is installed.
    SpeechUnavailable = SERVICE_UNAVAILABLE,
    /// Too many announcements wait to be spoken; try again later.
    SpeechBusy = SERVICE_UNAVAILABLE,
    /// Only in setup, not while a run is under way or offered for recovery.
    NotInSetup = CONFLICT,
    /// The track controller is not connected.
    NotConnected = CONFLICT,
    /// The command does not fit the state of the race now.
    NotAllowed = CONFLICT,
    /// The profile folder has no usable track or race profile.
    NoProfiles = CONFLICT,
    /// A race in heats needs at least one driver.
    NoEntrants = CONFLICT,
    /// The simulator is not the track's controller.
    NotSimulated = CONFLICT,
    /// A chaos switch is on: nothing starts or resumes until it is off.
    ChaosSwitchOn = CONFLICT,
    /// The settings do not make a valid race, e.g. a mini race of 0 laps.
    Invalid = BAD_REQUEST,
    /// The command is taken over the WebSocket only.
    WebsocketOnly = BAD_REQUEST,
    /// The track has no such lane.
    UnknownLane = NOT_FOUND,
    /// The lane has no relay in the track profile.
    NoRelay = CONFLICT,
    /// A connector test runs already.
    TestRunning = CONFLICT,
    /// No connector test runs.
    TestNotRunning = CONFLICT,
    /// The controller, or the connector under test, cannot do this.
    Unsupported = CONFLICT,
    /// The OSRP device has no setting with that key.
    UnknownSetting = NOT_FOUND,
    /// A value the device's setting does not take.
    InvalidSettingValue = BAD_REQUEST,
    /// A name the OSRP device would not take: longer than 32 bytes, or
    /// with a quote, a backslash or a control character.
    InvalidDeviceName = BAD_REQUEST,
    /// Only over a serial link (USB): a firmware update.
    SerialOnly = CONFLICT,
    /// The device refused or did not answer.
    DeviceRefused = BAD_GATEWAY,
    /// A firmware update, or the upload of an image, runs already.
    UpdateRunning = CONFLICT,
    /// The OSRP device runs a firmware of an older OSRP, which SlotPilot
    /// no longer speaks: update it over USB with the firmware's own tool.
    OldFirmware = CONFLICT,
    /// The OSRP device holds a configuration that is not SlotPilot's, e.g.
    /// of another program: it is left as it is.
    ForeignConfiguration = CONFLICT,
    /// The OSRP device found is the one the chosen track profile uses:
    /// manage it as that one, never through a session of its own.
    ProfileDevice = CONFLICT,
    /// No OSRP device answers on the serial port opened: something else
    /// is plugged in there, or nothing that speaks OSRP yet.
    NoOsrpDevice = CONFLICT,
    /// The firmware image is made for another board.
    WrongBoard = CONFLICT,
    /// The firmware image is one of an older OSRP, which SlotPilot no
    /// longer speaks.
    OldOsrpImage = CONFLICT,
    /// The OSRP device still runs the firmware of its last update on
    /// trial: it takes another only once it kept that one (or restarted).
    FirmwareOnTrial = CONFLICT,
    /// The firmware image cannot be sent as an update, e.g. an image of
    /// the Arduino Due linked to be flashed by cable.
    NotUpdateImage = CONFLICT,
    /// The firmware image is larger than the service or the device takes.
    ImageTooLarge = PAYLOAD_TOO_LARGE,
    /// The file is not a SlotPilot backup, or a broken one.
    InvalidBackup = BAD_REQUEST,
    /// The backup was made by a newer SlotPilot.
    BackupTooNew = CONFLICT,
    /// The backup is larger than the service accepts.
    BackupTooLarge = PAYLOAD_TOO_LARGE,
    /// The settings of automatic backups are not usable: a time that is
    /// not `HH:MM`, fewer than 1 or more than 1000 to keep, or a folder
    /// that is not an absolute path.
    InvalidBackupSettings = BAD_REQUEST,
    /// No backup file of the service has this name.
    UnknownBackup = NOT_FOUND,
    /// The file is not a roster file of drivers and cars, or a broken one.
    InvalidRoster = BAD_REQUEST,
    /// A profile with this id exists already.
    ProfileExists = CONFLICT,
    /// The result has no such entry to penalise.
    UnknownEntry = NOT_FOUND,
    /// The result has no such penalty.
    UnknownPenalty = NOT_FOUND,
    /// The penalty was already taken back.
    PenaltyRevoked = CONFLICT,
    /// This kind of penalty does not exist in this kind of result.
    PenaltyNotAllowed = CONFLICT,
    /// The result has no such correction.
    UnknownCorrection = NOT_FOUND,
    /// This kind of result takes no corrections: practice and the overall
    /// result of a race in heats.
    CorrectionNotAllowed = CONFLICT,
    /// The entry has no such lap to correct.
    NoSuchLap = CONFLICT,
    /// The lap time must be above 0 and end before the next lap does.
    InvalidLapTime = CONFLICT,
    /// Laps to add or take off must not be 0 nor leave fewer than none.
    InvalidLaps = CONFLICT,
    /// Only the latest correction of an entry still in force can be taken
    /// back.
    NotLatestCorrection = CONFLICT,
    /// The result belongs to the run under way; race control changes it.
    RunUnderWay = CONFLICT,
    /// The Piper voice catalogue on the internet cannot be read.
    CatalogUnavailable = BAD_GATEWAY,
    /// A voice of this name is installed already.
    VoiceExists = CONFLICT,
    /// A voice download runs already.
    DownloadRunning = CONFLICT,
    /// The uploaded files are no Piper voice (a `.onnx` model and its
    /// config).
    InvalidVoice = BAD_REQUEST,
    /// The voice is larger than the service accepts.
    VoiceTooLarge = PAYLOAD_TOO_LARGE,
    /// The service stops or restarts already.
    ShuttingDown = CONFLICT,
    /// Guests cannot sign up now: race control closed the sign-up, or the
    /// link is from an earlier opening.
    SignupClosed = GONE,
    /// Too many sign-ups in the last hour, from this device or in all;
    /// try again later.
    TooManySignups = TOO_MANY_REQUESTS,
    /// What a guest entered is not taken: no first name, a name, maker or
    /// model over 40 characters (a spoken name over 60), control
    /// characters, or a new car without maker and model.
    InvalidSignup = BAD_REQUEST,
    /// No sign-up with that id or token (decided ones are kept a week).
    UnknownSignup = NOT_FOUND,
    /// The sign-up was accepted, merged or rejected already.
    SignupDecided = CONFLICT,
    /// The Wi-Fi's name must have 1 to 32 bytes, its password 8 to 63
    /// characters (or none for an open network), without control
    /// characters.
    InvalidWifi = BAD_REQUEST,
    /// The sign-up opens for 1 to 72 hours.
    InvalidSignupHours = BAD_REQUEST,
    /// No Wi-Fi is set for the sign-up.
    NoWifi = NOT_FOUND,
    /// The request body is larger than the service accepts.
    TooLarge = PAYLOAD_TOO_LARGE,
    /// No such endpoint.
    NotFound = NOT_FOUND,
    /// The endpoint does not take this method; `Allow` lists those it
    /// takes.
    MethodNotAllowed = METHOD_NOT_ALLOWED,
    /// Something went wrong in the service; its log says what.
    Internal = INTERNAL_SERVER_ERROR,
}

impl ErrorCode {
    /// The code as it is sent, e.g. `bad_request`.
    pub(crate) fn name(self) -> String {
        match serde_json::to_value(self) {
            Ok(serde_json::Value::String(name)) => name,
            _ => unreachable!("an error code is a string"),
        }
    }
}

/// The codes as a string enum, described with each code's status and
/// meaning (utoipa drops the doc comments of unit variants).
impl utoipa::PartialSchema for ErrorCode {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        let mut description =
            String::from("Why a request was refused. Each code comes with one HTTP status:\n");
        for code in ErrorCode::ALL {
            description.push_str(&format!(
                "\n- `{}` ({}): {}",
                code.name(),
                code.status().as_u16(),
                code.meaning()
            ));
        }
        utoipa::openapi::schema::ObjectBuilder::new()
            .schema_type(utoipa::openapi::schema::Type::String)
            .enum_values(Some(ErrorCode::ALL.iter().map(|code| code.name())))
            .description(Some(description))
            .into()
    }
}

impl ToSchema for ErrorCode {}

/// The body of every error answer of the API.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Error)]
pub(crate) struct ErrorBody {
    /// Why the request was refused.
    error: ErrorCode,
    /// With `too_many_attempts`: after how many seconds to try again, as
    /// the `Retry-After` header says too.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(required = false, nullable = false)]
    retry_after_s: Option<u64>,
}

#[derive(Debug)]
pub(crate) enum ApiError {
    Code(ErrorCode),
    Auth(AuthError),
}

impl From<AuthError> for ApiError {
    fn from(error: AuthError) -> Self {
        ApiError::Auth(error)
    }
}

impl From<DbError> for ApiError {
    fn from(error: DbError) -> Self {
        tracing::error!("{error}");
        ApiError::Code(ErrorCode::Internal)
    }
}

impl From<JsonRejection> for ApiError {
    fn from(rejection: JsonRejection) -> Self {
        ApiError::Code(if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ErrorCode::TooLarge
        } else {
            ErrorCode::BadRequest
        })
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut retry_after_s = None;
        let code = match self {
            ApiError::Code(code) => code,
            ApiError::Auth(error) => match error {
                AuthError::Db(error) => {
                    tracing::error!("{error}");
                    ErrorCode::Internal
                }
                AuthError::Unauthorized => ErrorCode::Unauthorized,
                AuthError::Forbidden => ErrorCode::Forbidden,
                AuthError::SetupDone => ErrorCode::SetupDone,
                AuthError::WrongCredentials => ErrorCode::WrongCredentials,
                AuthError::TooManyAttempts(wait) => {
                    retry_after_s = Some(wait.as_secs_f64().ceil() as u64);
                    ErrorCode::TooManyAttempts
                }
                AuthError::InvalidName => ErrorCode::InvalidName,
                AuthError::PasswordTooShort => ErrorCode::PasswordTooShort,
                AuthError::PasswordTooLong => ErrorCode::PasswordTooLong,
                AuthError::NameTaken => ErrorCode::NameTaken,
                AuthError::UnknownUser => ErrorCode::UnknownUser,
                AuthError::LastAdmin => ErrorCode::LastAdmin,
                AuthError::OwnAccount => ErrorCode::OwnAccount,
                AuthError::InvalidLifetime => ErrorCode::InvalidLifetime,
                AuthError::LoginOnly => ErrorCode::LoginOnly,
                AuthError::InvalidExpiry => ErrorCode::InvalidExpiry,
                AuthError::UnknownToken => ErrorCode::UnknownToken,
            },
        };
        let mut response = (
            code.status(),
            Json(ErrorBody {
                error: code,
                retry_after_s,
            }),
        )
            .into_response();
        if let Some(seconds) = retry_after_s {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(seconds));
        }
        response
    }
}

pub(crate) type ApiResult<T> = Result<T, ApiError>;

/// Runs `work` on a thread that may block: password hashing takes a while,
/// and the database is synchronous.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AuthError> + Send + 'static,
) -> ApiResult<T> {
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => Ok(result?),
        Err(error) => {
            tracing::error!("{error}");
            Err(ApiError::Code(ErrorCode::Internal))
        }
    }
}

/// The answer to a successful setup or login: who is logged in, and the
/// session cookie.
fn logged_in(login: Login) -> Response {
    let cookie = session_cookie(&login.token, login.lifetime.as_secs());
    let body = Me::LoggedIn {
        user: login.user.into(),
    };
    ([(header::SET_COOKIE, cookie)], Json(body)).into_response()
}

/// Who is logged in
///
/// Whether the first administrator must still be created, nobody is logged
/// in, or who is; with an API token, the token's name and role.
///
/// Role: none.
#[utoipa::path(
    get,
    path = "/api/me",
    tag = "auth",
    operation_id = "getMe",
    extensions(("x-stability" = json!("stable"))),
    responses((status = OK, description = "Where the browser stands", body = Me))
)]
async fn me(State(auth): State<Auth>, headers: HeaderMap) -> ApiResult<Json<Me>> {
    let token = credential(&headers);
    let status = blocking(move || auth.status(token.as_deref())).await?;
    Ok(Json(match status {
        Status::Setup => Me::Setup,
        Status::LoggedOut { open } => Me::LoggedOut {
            open_race_control: open,
        },
        Status::LoggedIn(user) => Me::LoggedIn { user: user.into() },
        Status::Token(token) => Me::Token {
            token: TokenIdentity {
                id: token.id,
                name: token.name,
                role: token.role,
            },
        },
    }))
}

/// Create the first administrator
///
/// Only while no user exists; logs the new administrator in.
///
/// Role: none.
#[utoipa::path(
    post,
    path = "/api/setup",
    tag = "auth",
    operation_id = "setUp",
    extensions(("x-stability" = json!("stable"))),
    request_body = Credentials,
    responses(
        (status = OK, description = "The first administrator, now logged in", body = Me,
         headers(("Set-Cookie" = String, description = "The session cookie `slotpilot_session`"))),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or the \
                                              name (`invalid_name`) or password \
                                              (`password_too_short`, `password_too_long`) \
                                              is not allowed"),
        (status = CONFLICT, description = "The first administrator exists already (`setup_done`)"),
        OtherSite,
    )
)]
async fn setup(
    State(auth): State<Auth>,
    body: Result<Json<Credentials>, JsonRejection>,
) -> ApiResult<Response> {
    let Json(body) = body?;
    let login = blocking(move || auth.setup(&body.name, &body.password)).await?;
    Ok(logged_in(login))
}

/// Log in
///
/// Sets the session cookie, which lasts as the login settings say.
///
/// Role: none.
#[utoipa::path(
    post,
    path = "/api/login",
    tag = "auth",
    operation_id = "logIn",
    extensions(("x-stability" = json!("stable"))),
    request_body = Credentials,
    responses(
        (status = OK, description = "Logged in", body = Me, headers(("Set-Cookie" = String, description = "The session cookie `slotpilot_session`"))),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = UNAUTHORIZED, description = "Wrong name or password (`wrong_credentials`)"),
        (status = TOO_MANY_REQUESTS, description = "Too many failed logins from this address \
                                                    (`too_many_attempts`); `retry_after_s` and \
                                                    `Retry-After` say when to try again",
         headers(("Retry-After" = u64, description = "Seconds to wait"))),
        OtherSite,
    )
)]
async fn login(
    State(auth): State<Auth>,
    ConnectInfo(client): ConnectInfo<SocketAddr>,
    body: Result<Json<Credentials>, JsonRejection>,
) -> ApiResult<Response> {
    let Json(body) = body?;
    let login = blocking(move || {
        auth.login(&body.name, &body.password, client.ip())
            .inspect_err(|error| {
                tracing::info!("{}", auth.refused_login(&body.name, client.ip(), error));
            })
    })
    .await?;
    tracing::info!("{} logged in from {}", login.user.name, client.ip());
    Ok(logged_in(login))
}

/// Log out
///
/// Ends the session of the cookie sent, if any. An API token is not
/// ended by it; administrators revoke it.
///
/// Role: none.
#[utoipa::path(
    post,
    path = "/api/logout",
    tag = "auth",
    operation_id = "logOut",
    extensions(("x-stability" = json!("stable"))),
    responses(
        (status = NO_CONTENT, description = "Logged out, the session cookie cleared",
         headers(("Set-Cookie" = String, description = "The session cookie `slotpilot_session`"))),
        OtherSite,
    )
)]
async fn logout(State(auth): State<Auth>, headers: HeaderMap) -> ApiResult<Response> {
    let token = credential(&headers);
    blocking(move || auth.logout(token.as_deref())).await?;
    Ok((
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, session_cookie("", 0))],
    )
        .into_response())
}

/// Change one's own password
///
/// Needs the current password; an API token has none (`login_only`).
///
/// Role: any login.
#[utoipa::path(
    put,
    path = "/api/me/password",
    tag = "auth",
    operation_id = "changeOwnPassword",
    extensions(("x-stability" = json!("stable"))),
    request_body = PasswordChange,
    responses(
        (status = NO_CONTENT, description = "Changed; the user's other sessions ended"),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or the new \
                                              password is not allowed (`password_too_short`, \
                                              `password_too_long`)"),
        (status = UNAUTHORIZED, description = "No valid login (`unauthorized`), or the current \
                                               password is wrong (`wrong_credentials`)"),
        (status = FORBIDDEN, description = "The request came from a page of another site \
                                            (`forbidden`), or with an API token \
                                            (`login_only`)"),
        (status = TOO_MANY_REQUESTS, description = "Too many failed attempts from this address \
                                                    (`too_many_attempts`)",
         headers(("Retry-After" = u64, description = "Seconds to wait"))),
    )
)]
async fn change_password(
    State(auth): State<Auth>,
    ConnectInfo(client): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Result<Json<PasswordChange>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let Json(body) = body?;
    let token = credential(&headers);
    blocking(move || {
        auth.change_password(
            token.as_deref(),
            &body.current_password,
            &body.new_password,
            client.ip(),
        )
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// List users
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/users",
    tag = "users",
    operation_id = "listUsers",
    extensions(("x-stability" = json!("stable"))),
    responses(
        (status = OK, description = "Every user", body = Vec<UserDto>),
        NeedsLogin,
    )
)]
async fn users(State(auth): State<Auth>, headers: HeaderMap) -> ApiResult<Json<Vec<UserDto>>> {
    let token = credential(&headers);
    let users = blocking(move || auth.users(token.as_deref())).await?;
    Ok(Json(users.into_iter().map(UserDto::from).collect()))
}

/// Create a user
///
/// Role: administrator.
#[utoipa::path(
    post,
    path = "/api/users",
    tag = "users",
    operation_id = "createUser",
    extensions(("x-stability" = json!("stable"))),
    request_body = NewUser,
    responses(
        (status = CREATED, description = "The new user", body = UserDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or the \
                                              name (`invalid_name`) or password \
                                              (`password_too_short`, `password_too_long`) \
                                              is not allowed"),
        (status = CONFLICT, description = "A user of that name exists, ignoring case \
                                           (`name_taken`)"),
        NeedsLogin,
    )
)]
async fn create_user(
    State(auth): State<Auth>,
    headers: HeaderMap,
    body: Result<Json<NewUser>, JsonRejection>,
) -> ApiResult<(StatusCode, Json<UserDto>)> {
    let Json(body) = body?;
    let token = credential(&headers);
    let user =
        blocking(move || auth.create_user(token.as_deref(), &body.name, &body.password, body.role))
            .await?;
    Ok((StatusCode::CREATED, Json(user.into())))
}

/// Delete a user
///
/// Role: administrator.
#[utoipa::path(
    delete,
    path = "/api/users/{id}",
    tag = "users",
    operation_id = "deleteUser",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = i64, Path, description = "The user's id")),
    responses(
        (status = NO_CONTENT, description = "Deleted, with the user's sessions"),
        (status = NOT_FOUND, description = "No such user (`unknown_user`)"),
        (status = CONFLICT, description = "The last administrator (`last_admin`) or one's own \
                                           account (`own_account`)"),
        NeedsLogin,
    )
)]
async fn delete_user(
    State(auth): State<Auth>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let token = credential(&headers);
    blocking(move || auth.delete_user(token.as_deref(), id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Change a user's role
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/users/{id}/role",
    tag = "users",
    operation_id = "setUserRole",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = i64, Path, description = "The user's id")),
    request_body = RoleChange,
    responses(
        (status = OK, description = "The user with the new role", body = UserDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`)"),
        (status = NOT_FOUND, description = "No such user (`unknown_user`)"),
        (status = CONFLICT, description = "The last administrator would be demoted \
                                           (`last_admin`)"),
        NeedsLogin,
    )
)]
async fn set_role(
    State(auth): State<Auth>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<RoleChange>, JsonRejection>,
) -> ApiResult<Json<UserDto>> {
    let Json(body) = body?;
    let token = credential(&headers);
    let user = blocking(move || auth.set_role(token.as_deref(), id, body.role)).await?;
    Ok(Json(user.into()))
}

/// Set a user's password
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/users/{id}/password",
    tag = "users",
    operation_id = "setUserPassword",
    extensions(("x-stability" = json!("stable"))),
    params(("id" = i64, Path, description = "The user's id")),
    request_body = PasswordSet,
    responses(
        (status = NO_CONTENT, description = "Set; the user's sessions ended"),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or the \
                                              password is not allowed (`password_too_short`, \
                                              `password_too_long`)"),
        (status = NOT_FOUND, description = "No such user (`unknown_user`)"),
        NeedsLogin,
    )
)]
async fn set_password(
    State(auth): State<Auth>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    body: Result<Json<PasswordSet>, JsonRejection>,
) -> ApiResult<StatusCode> {
    let Json(body) = body?;
    let token = credential(&headers);
    blocking(move || auth.set_password(token.as_deref(), id, &body.password)).await?;
    Ok(StatusCode::NO_CONTENT)
}

const SECONDS_PER_HOUR: u64 = 60 * 60;

/// Read the login settings
///
/// Role: administrator.
#[utoipa::path(
    get,
    path = "/api/settings",
    tag = "settings",
    operation_id = "getLoginSettings",
    extensions(("x-stability" = json!("experimental"))),
    responses(
        (status = OK, description = "The login settings", body = SettingsDto),
        NeedsLogin,
    )
)]
async fn settings(State(auth): State<Auth>, headers: HeaderMap) -> ApiResult<Json<SettingsDto>> {
    let token = credential(&headers);
    let (lifetime, open) = blocking(move || {
        let token = token.as_deref();
        Ok((
            auth.session_lifetime(token)?,
            auth.open_race_control(token)?,
        ))
    })
    .await?;
    Ok(Json(SettingsDto {
        session_lifetime_h: lifetime.as_secs().div_ceil(SECONDS_PER_HOUR),
        open_race_control: open,
    }))
}

/// Change the login settings
///
/// The lifetime applies to logins made from now on; opening race control
/// to everyone applies at once.
///
/// Role: administrator.
#[utoipa::path(
    put,
    path = "/api/settings",
    tag = "settings",
    operation_id = "setLoginSettings",
    extensions(("x-stability" = json!("experimental"))),
    request_body = SettingsDto,
    responses(
        (status = OK, description = "The login settings as saved", body = SettingsDto),
        (status = BAD_REQUEST, description = "Not the expected JSON (`bad_request`), or a \
                                              lifetime out of range (`invalid_lifetime`)"),
        NeedsLogin,
    )
)]
async fn set_settings(
    State(auth): State<Auth>,
    headers: HeaderMap,
    body: Result<Json<SettingsDto>, JsonRejection>,
) -> ApiResult<Json<SettingsDto>> {
    let Json(body) = body?;
    let token = credential(&headers);
    let lifetime = body
        .session_lifetime_h
        .checked_mul(SECONDS_PER_HOUR)
        .map(Duration::from_secs)
        .ok_or(ApiError::Code(ErrorCode::InvalidLifetime))?;
    let open = body.open_race_control;
    blocking(move || {
        let token = token.as_deref();
        auth.set_session_lifetime(token, lifetime)?;
        auth.set_open_race_control(token, open)
    })
    .await?;
    Ok(Json(body))
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, SocketAddr};

    use axum::Router;
    use axum::body::Body;
    use axum::extract::connect_info::MockConnectInfo;
    use serde_json::{Value, json};
    use slotpilot_store::Database;
    use tower::ServiceExt;

    use super::*;
    use crate::test_support::{self, Login};

    fn service() -> Router {
        let (router, _) = router(Auth::new(Database::open_in_memory().unwrap())).split_for_parts();
        router.layer(MockConnectInfo(SocketAddr::from((Ipv4Addr::LOCALHOST, 1))))
    }

    struct Reply {
        status: StatusCode,
        headers: HeaderMap,
        body: Value,
    }

    impl Reply {
        /// The session token the reply sets.
        fn token(&self) -> String {
            let cookie = self.headers[header::SET_COOKIE].to_str().unwrap();
            let token = cookie
                .strip_prefix(&format!("{SESSION_COOKIE}="))
                .unwrap()
                .split(';')
                .next()
                .unwrap();
            token.to_owned()
        }
    }

    async fn call(
        service: &Router,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> Reply {
        let mut request = test_support::request(method, path, Login::None);
        if let Some(token) = token {
            // Among other cookies, as browsers send it.
            request = request.header(
                header::COOKIE,
                format!("theme=dark; {SESSION_COOKIE}={token}"),
            );
        }
        let request = match body {
            Some(body) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        }
        .unwrap();
        let reply = test_support::send(service, request).await;
        Reply {
            status: reply.status,
            body: reply.json(),
            headers: reply.headers,
        }
    }

    /// A service with the administrator Anna, and her session token.
    async fn with_admin() -> (Router, String) {
        let service = service();
        let reply = call(
            &service,
            Method::POST,
            "/api/setup",
            None,
            Some(json!({"name": "Anna", "password": "anna-password"})),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK);
        let token = reply.token();
        (service, token)
    }

    #[tokio::test]
    async fn wrong_bodies_are_refused_with_the_error_body() {
        let service = service();
        let send = |content_type: &'static str, body: Vec<u8>| {
            let service = service.clone();
            async move {
                let request = test_support::request(Method::POST, "/api/login", Login::None)
                    .header(header::CONTENT_TYPE, content_type)
                    .body(Body::from(body))
                    .unwrap();
                let reply = test_support::send(&service, request).await;
                (
                    reply.status,
                    serde_json::from_slice::<Value>(&reply.bytes).unwrap(),
                )
            }
        };
        let bad = json!({"error": "bad_request"});
        for (content_type, body) in [
            ("application/json", b"{\"name\": ".to_vec()),
            (
                "application/json",
                br#"{"name": 1, "password": "x"}"#.to_vec(),
            ),
            ("text/plain", br#"{"name": "a", "password": "b"}"#.to_vec()),
        ] {
            assert_eq!(
                send(content_type, body).await,
                (StatusCode::BAD_REQUEST, bad.clone())
            );
        }
        // Over axum's default limit of 2 MB.
        let mut large = br#"{"name": ""#.to_vec();
        large.resize(3 * 1024 * 1024, b'a');
        large.extend_from_slice(br#"", "password": "x"}"#);
        assert_eq!(
            send("application/json", large).await,
            (StatusCode::PAYLOAD_TOO_LARGE, json!({"error": "too_large"}))
        );
    }

    #[test]
    fn the_session_token_is_read_from_the_cookies() {
        let mut headers = HeaderMap::new();
        assert_eq!(session_token(&headers), None);
        headers.insert(
            header::COOKIE,
            HeaderValue::from_static("a=1; slotpilot_session=abc ; b=2"),
        );
        assert_eq!(session_token(&headers).as_deref(), Some("abc"));
    }

    fn headers(pairs: &[(header::HeaderName, &'static str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in pairs {
            headers.append(name, HeaderValue::from_static(value));
        }
        headers
    }

    const API_TOKEN: &str = "sp_00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
    const SESSION: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

    #[test]
    fn a_bearer_token_wins_over_the_cookie() {
        let cookie = (
            header::COOKIE,
            "slotpilot_session=00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        );
        let bearer = (
            header::AUTHORIZATION,
            "Bearer sp_00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        );
        assert_eq!(credential(&headers(&[])), None);
        assert_eq!(
            credential(&headers(std::slice::from_ref(&cookie))).as_deref(),
            Some(SESSION)
        );
        assert_eq!(
            credential(&headers(std::slice::from_ref(&bearer))).as_deref(),
            Some(API_TOKEN)
        );
        assert_eq!(
            credential(&headers(&[cookie.clone(), bearer])).as_deref(),
            Some(API_TOKEN)
        );
        // The scheme in any case; other schemes are no bearer.
        let lower = (
            header::AUTHORIZATION,
            "bearer sp_00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        );
        assert_eq!(credential(&headers(&[lower])).as_deref(), Some(API_TOKEN));
        let basic = (header::AUTHORIZATION, "Basic YTpi");
        assert_eq!(
            credential(&headers(&[cookie.clone(), basic])).as_deref(),
            Some(SESSION)
        );
        // A bearer that is no API token is no login, and the cookie does
        // not count then either; an API token in the cookie counts not.
        let session_as_bearer = (
            header::AUTHORIZATION,
            "Bearer 00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        );
        assert_eq!(
            credential(&headers(&[cookie, session_as_bearer])).as_deref(),
            Some("")
        );
        let token_cookie = (
            header::COOKIE,
            "slotpilot_session=sp_00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        );
        assert_eq!(credential(&headers(&[token_cookie])), None);
    }

    #[test]
    fn a_websocket_takes_a_token_from_anywhere_and_the_cookie_from_its_own_pages() {
        let host = (header::HOST, test_support::HOST);
        let own = (header::ORIGIN, test_support::ORIGIN);
        let foreign = (header::ORIGIN, "http://evil.example");
        let cookie = (
            header::COOKIE,
            "slotpilot_session=00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        );
        let bearer = (
            header::AUTHORIZATION,
            "Bearer sp_00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        );
        let ws =
            |pairs: &[(header::HeaderName, &'static str)]| websocket_credential(&headers(pairs));
        assert_eq!(
            ws(&[host.clone(), own, cookie.clone()]).as_deref(),
            Some(SESSION)
        );
        assert_eq!(
            ws(&[host.clone(), cookie.clone()]).as_deref(),
            Some(SESSION)
        );
        assert_eq!(ws(&[host.clone(), foreign.clone(), cookie]), None);
        assert_eq!(
            ws(&[host.clone(), foreign, bearer.clone()]).as_deref(),
            Some(API_TOKEN)
        );
        assert_eq!(ws(&[host, bearer]).as_deref(), Some(API_TOKEN));
    }

    /// A service with the administrator Anna, her session token, and API
    /// tokens of race control and an administrator.
    fn with_tokens() -> (Router, Auth, String, String, String) {
        let auth = Auth::new(Database::open_in_memory().unwrap());
        let admin = auth.setup("Anna", "anna-password").unwrap().token;
        let staff = auth
            .create_token(Some(&admin), "Board", Role::RaceControl, None)
            .unwrap()
            .secret;
        let root = auth
            .create_token(Some(&admin), "Robot", Role::Admin, None)
            .unwrap()
            .secret;
        let (router, _) = router(auth.clone()).split_for_parts();
        let service = router.layer(MockConnectInfo(SocketAddr::from((Ipv4Addr::LOCALHOST, 1))));
        (service, auth, admin, staff, root)
    }

    async fn call_with(
        service: &Router,
        method: Method,
        path: &str,
        extra: &[(header::HeaderName, String)],
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = test_support::request(method, path, Login::None);
        for (name, value) in extra {
            request = request.header(name, value);
        }
        let request = match body {
            Some(body) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        }
        .unwrap();
        let reply = test_support::send(service, request).await;
        (reply.status, reply.json())
    }

    fn bearer(token: &str) -> (header::HeaderName, String) {
        (header::AUTHORIZATION, format!("Bearer {token}"))
    }

    fn cookie(token: &str) -> (header::HeaderName, String) {
        (header::COOKIE, format!("{SESSION_COOKIE}={token}"))
    }

    #[tokio::test]
    async fn a_bearer_token_has_its_role_on_every_endpoint() {
        let (service, auth, admin, staff, root) = with_tokens();
        let users = |extra: Vec<(header::HeaderName, String)>| {
            let service = service.clone();
            async move {
                call_with(&service, Method::GET, "/api/users", &extra, None)
                    .await
                    .0
            }
        };
        assert_eq!(users(vec![bearer(&root)]).await, StatusCode::OK);
        assert_eq!(users(vec![bearer(&staff)]).await, StatusCode::FORBIDDEN);
        assert_eq!(
            users(vec![bearer(API_TOKEN)]).await,
            StatusCode::UNAUTHORIZED
        );
        // A bearer header wins: a failing token is no login, cookie or not.
        assert_eq!(
            users(vec![cookie(&admin), bearer(API_TOKEN)]).await,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            users(vec![cookie(&admin), bearer(&staff)]).await,
            StatusCode::FORBIDDEN
        );
        // Revoked: no login from the next request on.
        let id = auth.tokens(Some(&admin)).unwrap()[0].id;
        auth.revoke_token(Some(&admin), id).unwrap();
        assert_eq!(users(vec![bearer(&root)]).await, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn me_names_the_token() {
        let (service, _auth, admin, staff, _root) = with_tokens();
        let (status, me) =
            call_with(&service, Method::GET, "/api/me", &[bearer(&staff)], None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            me,
            json!({"state": "token", "token": {"id": 1, "name": "Board", "role": "race_control"}})
        );
        crate::openapi::assert_matches(json!({"$ref": "#/components/schemas/Me"}), &me);
        let (_, me) = call_with(
            &service,
            Method::GET,
            "/api/me",
            &[cookie(&admin), bearer(API_TOKEN)],
            None,
        )
        .await;
        assert_eq!(
            me,
            json!({"state": "logged_out", "open_race_control": false})
        );
    }

    #[tokio::test]
    async fn a_token_changes_no_password() {
        let (service, _auth, _admin, _staff, root) = with_tokens();
        let (status, body) = call_with(
            &service,
            Method::PUT,
            "/api/me/password",
            &[bearer(&root)],
            Some(json!({"current_password": "anna-password", "new_password": "new-password"})),
        )
        .await;
        assert_eq!(
            (status, body),
            (StatusCode::FORBIDDEN, json!({"error": "login_only"}))
        );
    }

    #[tokio::test]
    async fn requests_with_a_token_may_come_from_anywhere() {
        let (service, _auth, admin, _staff, root) = with_tokens();
        let foreign = (header::ORIGIN, "http://evil.example".to_owned());
        let new_user =
            |name: &str| json!({"name": name, "password": "max-password", "role": "race_control"});
        let (status, _) = call_with(
            &service,
            Method::POST,
            "/api/users",
            &[foreign.clone(), bearer(&root)],
            Some(new_user("Max")),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        // The cookie only from the service's own pages.
        let (status, body) = call_with(
            &service,
            Method::POST,
            "/api/users",
            &[foreign.clone(), cookie(&admin)],
            Some(new_user("Eve")),
        )
        .await;
        assert_eq!(
            (status, body),
            (StatusCode::FORBIDDEN, json!({"error": "forbidden"}))
        );
        // A failing bearer header does not open the door for the cookie.
        let (status, _) = call_with(
            &service,
            Method::POST,
            "/api/users",
            &[foreign, cookie(&admin), bearer(API_TOKEN)],
            Some(new_user("Eve")),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[test]
    fn requests_from_other_sites_are_recognised() {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, HeaderValue::from_static(test_support::HOST));
        assert!(same_origin(&headers));
        headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://Track.local:8080"),
        );
        assert!(same_origin(&headers));
        headers.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://evil.example"),
        );
        assert!(!same_origin(&headers));
        headers.insert(header::ORIGIN, HeaderValue::from_static("null"));
        assert!(!same_origin(&headers));
    }

    #[test]
    fn the_cookie_is_http_only_and_same_site() {
        let cookie = session_cookie("abc", 60);
        assert_eq!(
            cookie,
            "slotpilot_session=abc; HttpOnly; SameSite=Strict; Path=/; Max-Age=60"
        );
    }

    #[tokio::test]
    async fn a_new_service_asks_for_the_first_admin() {
        let service = service();
        let reply = call(&service, Method::GET, "/api/me", None, None).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.body, json!({"state": "setup"}));
    }

    #[tokio::test]
    async fn setup_logs_the_first_admin_in_and_then_closes() {
        let (service, token) = with_admin().await;
        let reply = call(&service, Method::GET, "/api/me", Some(&token), None).await;
        assert_eq!(
            reply.body,
            json!({"state": "logged_in", "user": {"id": 1, "name": "Anna", "role": "admin"}})
        );
        let reply = call(&service, Method::GET, "/api/me", None, None).await;
        assert_eq!(
            reply.body,
            json!({"state": "logged_out", "open_race_control": false})
        );

        let reply = call(
            &service,
            Method::POST,
            "/api/setup",
            None,
            Some(json!({"name": "Eve", "password": "eve-password"})),
        )
        .await;
        assert_eq!(reply.status, StatusCode::CONFLICT);
        assert_eq!(reply.body, json!({"error": "setup_done"}));
    }

    #[tokio::test]
    async fn login_sets_the_cookie_and_logout_ends_it() {
        let (service, _) = with_admin().await;
        let reply = call(
            &service,
            Method::POST,
            "/api/login",
            None,
            Some(json!({"name": "Anna", "password": "anna-password"})),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.body["state"], "logged_in");
        let cookie = reply.headers[header::SET_COOKIE].to_str().unwrap();
        assert!(cookie.ends_with("; HttpOnly; SameSite=Strict; Path=/; Max-Age=43200"));
        let token = reply.token();

        let reply = call(&service, Method::POST, "/api/logout", Some(&token), None).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
        assert!(
            reply.headers[header::SET_COOKIE]
                .to_str()
                .unwrap()
                .contains("Max-Age=0")
        );
        let reply = call(&service, Method::GET, "/api/me", Some(&token), None).await;
        assert_eq!(
            reply.body,
            json!({"state": "logged_out", "open_race_control": false})
        );
    }

    #[tokio::test]
    async fn wrong_logins_are_refused_and_then_slowed_down() {
        let (service, _) = with_admin().await;
        let wrong = json!({"name": "Anna", "password": "wrong-password"});
        for _ in 0..3 {
            let reply = call(
                &service,
                Method::POST,
                "/api/login",
                None,
                Some(wrong.clone()),
            )
            .await;
            assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
            assert_eq!(reply.body, json!({"error": "wrong_credentials"}));
        }
        let reply = call(&service, Method::POST, "/api/login", None, Some(wrong)).await;
        assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            reply.body,
            json!({"error": "too_many_attempts", "retry_after_s": 1})
        );
        assert_eq!(reply.headers[header::RETRY_AFTER], "1");
    }

    #[tokio::test]
    async fn malformed_bodies_are_bad_requests() {
        let service = service();
        let reply = call(
            &service,
            Method::POST,
            "/api/setup",
            None,
            Some(json!({"name": "Anna"})),
        )
        .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        assert_eq!(reply.body, json!({"error": "bad_request"}));
    }

    #[tokio::test]
    async fn changes_from_other_sites_are_forbidden() {
        let service = service();
        let request = test_support::request(Method::POST, "/api/setup", Login::None)
            .header(header::ORIGIN, "http://evil.example")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({"name": "Eve", "password": "eve-password"}).to_string(),
            ))
            .unwrap();
        let response = service.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let reply = call(&service, Method::GET, "/api/me", None, None).await;
        assert_eq!(reply.body, json!({"state": "setup"}));
    }

    #[tokio::test]
    async fn admins_manage_users() {
        let (service, admin) = with_admin().await;
        let reply = call(
            &service,
            Method::POST,
            "/api/users",
            Some(&admin),
            Some(json!({"name": "Max", "password": "max-password", "role": "race_control"})),
        )
        .await;
        assert_eq!(reply.status, StatusCode::CREATED);
        assert_eq!(
            reply.body,
            json!({"id": 2, "name": "Max", "role": "race_control"})
        );

        let reply = call(&service, Method::GET, "/api/users", Some(&admin), None).await;
        assert_eq!(
            reply.body,
            json!([
                {"id": 1, "name": "Anna", "role": "admin"},
                {"id": 2, "name": "Max", "role": "race_control"},
            ])
        );

        let reply = call(
            &service,
            Method::PUT,
            "/api/users/2/role",
            Some(&admin),
            Some(json!({"role": "admin"})),
        )
        .await;
        assert_eq!(reply.body, json!({"id": 2, "name": "Max", "role": "admin"}));

        let reply = call(&service, Method::DELETE, "/api/users/2", Some(&admin), None).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
        let reply = call(&service, Method::DELETE, "/api/users/2", Some(&admin), None).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);
        assert_eq!(reply.body, json!({"error": "unknown_user"}));
        let reply = call(&service, Method::DELETE, "/api/users/1", Some(&admin), None).await;
        assert_eq!(reply.status, StatusCode::CONFLICT);
        assert_eq!(reply.body, json!({"error": "own_account"}));
    }

    #[tokio::test]
    async fn user_management_needs_an_admin() {
        let (service, admin) = with_admin().await;
        call(
            &service,
            Method::POST,
            "/api/users",
            Some(&admin),
            Some(json!({"name": "Max", "password": "max-password", "role": "race_control"})),
        )
        .await;
        let staff = call(
            &service,
            Method::POST,
            "/api/login",
            None,
            Some(json!({"name": "Max", "password": "max-password"})),
        )
        .await
        .token();

        let reply = call(&service, Method::GET, "/api/users", Some(&staff), None).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);
        assert_eq!(reply.body, json!({"error": "forbidden"}));
        let reply = call(&service, Method::GET, "/api/users", None, None).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        assert_eq!(reply.body, json!({"error": "unauthorized"}));
    }

    #[tokio::test]
    async fn admins_open_race_control_to_everyone() {
        let (service, admin) = with_admin().await;
        let open = json!({"session_lifetime_h": 12, "open_race_control": true});
        let reply = call(
            &service,
            Method::PUT,
            "/api/settings",
            Some(&admin),
            Some(open.clone()),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.body, open);
        let reply = call(&service, Method::GET, "/api/settings", Some(&admin), None).await;
        assert_eq!(reply.body, open);
        let reply = call(&service, Method::GET, "/api/me", None, None).await;
        assert_eq!(
            reply.body,
            json!({"state": "logged_out", "open_race_control": true})
        );
        // Without a login: still not the admin area, nor the settings.
        for path in ["/api/settings", "/api/users"] {
            let reply = call(&service, Method::GET, path, None, None).await;
            assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{path}");
        }
        let reply = call(
            &service,
            Method::PUT,
            "/api/settings",
            None,
            Some(json!({"session_lifetime_h": 12})),
        )
        .await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        // Left out, it is off.
        let reply = call(
            &service,
            Method::PUT,
            "/api/settings",
            Some(&admin),
            Some(json!({"session_lifetime_h": 12})),
        )
        .await;
        assert_eq!(reply.body["open_race_control"], false);
        let reply = call(&service, Method::GET, "/api/me", None, None).await;
        assert_eq!(reply.body["open_race_control"], false);
    }

    #[tokio::test]
    async fn admins_set_how_long_logins_last() {
        let (service, admin) = with_admin().await;
        let reply = call(&service, Method::GET, "/api/settings", Some(&admin), None).await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(
            reply.body,
            json!({"session_lifetime_h": 12, "open_race_control": false})
        );

        let two = json!({"session_lifetime_h": 2, "open_race_control": false});
        let reply = call(
            &service,
            Method::PUT,
            "/api/settings",
            Some(&admin),
            Some(two.clone()),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert_eq!(reply.body, two);
        let reply = call(&service, Method::GET, "/api/settings", Some(&admin), None).await;
        assert_eq!(reply.body, two);
        let reply = call(
            &service,
            Method::POST,
            "/api/login",
            None,
            Some(json!({"name": "Anna", "password": "anna-password"})),
        )
        .await;
        let cookie = reply.headers[header::SET_COOKIE].to_str().unwrap();
        assert!(cookie.contains("Max-Age=7200"), "{cookie}");

        for wrong in [0, 721, u64::MAX] {
            let reply = call(
                &service,
                Method::PUT,
                "/api/settings",
                Some(&admin),
                Some(json!({"session_lifetime_h": wrong})),
            )
            .await;
            assert_eq!(reply.status, StatusCode::BAD_REQUEST);
            assert_eq!(reply.body, json!({"error": "invalid_lifetime"}));
        }
        let reply = call(&service, Method::GET, "/api/settings", None, None).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn users_change_their_password() {
        let (service, token) = with_admin().await;
        let reply = call(
            &service,
            Method::PUT,
            "/api/me/password",
            Some(&token),
            Some(json!({"current_password": "anna-password", "new_password": "short"})),
        )
        .await;
        assert_eq!(reply.body, json!({"error": "password_too_short"}));
        let reply = call(
            &service,
            Method::PUT,
            "/api/me/password",
            Some(&token),
            Some(json!({"current_password": "anna-password", "new_password": "a-new-password"})),
        )
        .await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
        let reply = call(
            &service,
            Method::POST,
            "/api/login",
            None,
            Some(json!({"name": "Anna", "password": "a-new-password"})),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK);
    }

    #[tokio::test]
    async fn admins_set_other_users_passwords() {
        let (service, admin) = with_admin().await;
        call(
            &service,
            Method::POST,
            "/api/users",
            Some(&admin),
            Some(json!({"name": "Max", "password": "max-password", "role": "race_control"})),
        )
        .await;
        let max = call(
            &service,
            Method::POST,
            "/api/login",
            None,
            Some(json!({"name": "Max", "password": "max-password"})),
        )
        .await
        .token();

        let reply = call(
            &service,
            Method::PUT,
            "/api/users/2/password",
            Some(&max),
            Some(json!({"password": "taken-over"})),
        )
        .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);
        let reply = call(
            &service,
            Method::PUT,
            "/api/users/2/password",
            Some(&admin),
            Some(json!({"password": "short"})),
        )
        .await;
        assert_eq!(reply.body, json!({"error": "password_too_short"}));
        let reply = call(
            &service,
            Method::PUT,
            "/api/users/9/password",
            Some(&admin),
            Some(json!({"password": "a-new-password"})),
        )
        .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND);

        let reply = call(
            &service,
            Method::PUT,
            "/api/users/2/password",
            Some(&admin),
            Some(json!({"password": "a-new-password"})),
        )
        .await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT);
        // Max's session has ended, and only the new password works.
        let reply = call(&service, Method::GET, "/api/me", Some(&max), None).await;
        assert_eq!(
            reply.body,
            json!({"state": "logged_out", "open_race_control": false})
        );
        let reply = call(
            &service,
            Method::POST,
            "/api/login",
            None,
            Some(json!({"name": "Max", "password": "a-new-password"})),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK);
        // The admin stays logged in.
        let reply = call(&service, Method::GET, "/api/me", Some(&admin), None).await;
        assert_eq!(reply.body["state"], "logged_in");
    }

    #[tokio::test]
    async fn admins_cannot_delete_themselves() {
        let (service, admin) = with_admin().await;
        call(
            &service,
            Method::POST,
            "/api/users",
            Some(&admin),
            Some(json!({"name": "Max", "password": "max-password", "role": "admin"})),
        )
        .await;
        let reply = call(&service, Method::DELETE, "/api/users/1", Some(&admin), None).await;
        assert_eq!(reply.status, StatusCode::CONFLICT);
        assert_eq!(reply.body, json!({"error": "own_account"}));
        let reply = call(&service, Method::GET, "/api/users", Some(&admin), None).await;
        assert_eq!(reply.body.as_array().unwrap().len(), 2);
    }
}
