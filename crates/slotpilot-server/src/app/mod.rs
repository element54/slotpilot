//! Shared service state: the session, the simulator, the link to the
//! track controller and the channel that carries snapshots to every
//! connected browser.

use std::collections::VecDeque;
use std::fs;
use std::io::{Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use slotpilot_cc::{Controller, Drive, Lights, TrackEvent};
use slotpilot_cc_adalight::Lamp;
use slotpilot_cc_sim::{SIMULATOR_LANES, SimError, Simulator};
use slotpilot_core::LockExt;
use slotpilot_store::{
    Appearance, AtomicFile, BACKUPS_FOLDER, BackupError, BackupNotice, CarId, CommandAction,
    CommandGiver, Content, Database, DatabaseCopy, DevicePin, DriverId, Extensions, Invalid,
    LaneAssignment, LoggedCommand, OnFailure, ProfileDir, Profiles, RecordError, ResultKind, Role,
    SpeechSettings, StagedRestore, TeamId, checked_run_name, db, utc_timestamp,
};
use tokio::sync::broadcast::{self, error::RecvError};

use crate::auth::Caller;
use crate::command_log;
use crate::connector::{Link, LinkStatus, Links, Target};
use crate::journal::{JournalBacklog, JournalChange, JournalEntry};
use crate::latency::{self, DisplayLatency, Latency, Measurement};
use serde::Serialize;

use crate::devices::{DeviceEvent, DeviceGroup, DeviceId, device_list, has_timing_inputs};
use crate::plugin_log::PluginLogs;
use crate::profile_api::track_logo_url;
use crate::protocol::{
    AppearanceNotice, CarRef, ClientMessage, ControllerError, DeviceClock, DeviceDto, DeviceState,
    EntrantInput, ErrorCode, LampDto, PodiumSeriesDto, ProfileRef, RaceStatus, ReplayScope,
    SeriesChoice, ServerMessage, SignupNotice, Snapshot, SpeechDto, Status,
};
use crate::replay::{Known, KnownLane, Replay, ReplayChange, ReplayPlayer, people_of};
use crate::roster::{EntrantError, Roster};
use crate::sample;
use crate::session::{Command, ResultChange, Session, SessionError, SetupChoices};

#[derive(Clone)]
pub struct App {
    session: Arc<Mutex<Session>>,
    /// Held through a whole [`publish`](Self::publish), and while a new
    /// browser's first status and snapshot are made, so the journal, the
    /// results and the messages to the browsers follow the session's
    /// changes in the order they happened. Taken before every other lock,
    /// never while holding one.
    publishing: Arc<Mutex<()>>,
    sim: Simulator,
    /// Which devices of the track are wanted and how their connections
    /// stand.
    links: Links,
    profile_dir: Arc<ProfileDir>,
    roster: Roster,
    updates: broadcast::Sender<String>,
    /// Whether profile files changed while something ran; the session gets
    /// them at the next return to setup.
    profiles_changed: Arc<AtomicBool>,
    /// A firmware update of the OSRP device runs: nothing starts meanwhile.
    firmware_updating: Arc<AtomicBool>,
    /// When the race clock was last written to the journal.
    clock_written: Arc<Mutex<Option<Instant>>>,
    /// The journal changes a failed write left, written first the next
    /// time.
    journal_backlog: Arc<Mutex<JournalBacklog>>,
    /// The setup choices last written to the database.
    choices_written: Arc<Mutex<Option<SetupChoices>>>,
    /// The track power last switched, per lane.
    power_switched: Arc<Mutex<Option<Vec<bool>>>>,
    /// What the controller was last told of the cars.
    drive_switched: Arc<Mutex<Option<Drive>>>,
    /// The start lights last shown on the controller's lamps.
    lights_switched: Arc<Mutex<Option<Lights>>>,
    /// Relays switched by an administrator in setup to test the wiring;
    /// the race takes the power back once it leaves setup.
    power_test: Arc<Mutex<Option<Vec<bool>>>>,
    /// How long passes take to show in the browsers.
    latency: Arc<Mutex<Latency>>,
    /// The timing point each lane's simulated car passed last since
    /// start/finish (0: none yet).
    sim_points: Arc<Mutex<Vec<usize>>>,
    /// What the displays speak, as administrators set it; kept in the
    /// database.
    speech: Arc<Mutex<SpeechSettings>>,
    /// The status last sent to every browser, as JSON; sent again only
    /// when it changes.
    status_sent: Arc<Mutex<Option<String>>>,
    /// Held while a backup is written or one is restored, so neither reads
    /// the data folder while the other changes it.
    backup_busy: Arc<Mutex<()>>,
    /// A race ended since the last automatic backup that worked.
    race_ended: Arc<AtomicBool>,
    /// What race control is told about automatic backups.
    backup_notice: Arc<Mutex<Option<BackupNotice>>>,
    /// Guests signing themselves up, as the status tells race control.
    signup_notice: Arc<Mutex<SignupNotice>>,
    /// What the sign-up's QR codes carried when last read, the key of an
    /// opening and the Wi-Fi, to tell when `SignupNotice::revision` moves.
    signup_codes: Arc<Mutex<Option<SignupCodesSeen>>>,
    /// The extension packages of the data folder, with what was checked
    /// of them: one for the whole service.
    extensions: Extensions,
    /// The theme chosen per area as the status tells every page, with
    /// the revision of the look. Held while the choice is changed.
    appearance: Arc<Mutex<AppearanceNotice>>,
    /// The revision of the race views of packages, as the status tells
    /// every display ([`App::views_changed`]).
    views_revision: Arc<AtomicU64>,
    /// The revision of the presets of race views, as the status tells
    /// every page ([`App::presets_changed`]).
    presets_revision: Arc<AtomicU64>,
    /// The log of each plugin (`plugin_log.rs`).
    plugin_logs: PluginLogs,
    /// The series table last worked out for the winner screen: of which
    /// run, at which results stamp.
    podium_series: Arc<Mutex<Option<KeptSeries>>>,
    /// The race evening open, if any, and its section set up last.
    pub(crate) evening: Arc<Mutex<crate::evening::EveningRuntime>>,
    /// The replay race control plays on every display, if any.
    replay: Arc<Mutex<Option<ReplayPlayer>>>,
}

/// A series table for the winner screen: the run, the results stamp it
/// was worked out at, and the table (none if the run counts for no
/// series).
type KeptSeries = (String, u64, Option<PodiumSeriesDto>);

/// Who sends a command: what their login lets them do, and the name the
/// logs keep.
#[derive(Debug, Clone, Default)]
pub struct Sender {
    /// `None`: not logged in.
    role: Option<Role>,
    giver: Option<CommandGiver>,
}

impl Sender {
    /// The sender of a request from `caller`; `None`: without a login.
    pub fn of(caller: Option<&Caller>) -> Self {
        Self {
            role: caller.map(Caller::role),
            giver: caller.and_then(Caller::giver),
        }
    }
}

/// Nobody by name, for tests that only need a role.
#[cfg(test)]
impl From<Option<Role>> for Sender {
    fn from(role: Option<Role>) -> Self {
        Self { role, giver: None }
    }
}

/// What the page for testing the track profile shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct Diagnostics {
    pub track: ProfileRef,
    /// The devices of the track profile, in its order.
    pub devices: Vec<DeviceDiagnosticsDto>,
    /// The track power per lane, as last switched.
    pub power: Vec<bool>,
    /// Whether relays may be switched now: in setup, with a relay on a
    /// connected device.
    pub can_switch: bool,
    /// Whether the lamps of an LED start light may be lit now: in setup,
    /// with one connected.
    pub can_test_lamps: bool,
    /// How long passes took to show, per display.
    pub latency: Vec<DisplayLatency>,
    /// Whether passes are measured: off until an administrator switches it
    /// on, and after a restart.
    pub latency_on: bool,
}

/// A device of the track profile as the page for testing it shows it. Only
/// a connected device has a clock, levels and information.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct DeviceDiagnosticsDto {
    pub device: DeviceDto,
    /// The device's clock, in ms.
    #[schema(required = true)]
    pub clock_ms: Option<u64>,
    /// The levels of the device's inputs and outputs; `None` if it has
    /// none to show, such as the simulator, or is not connected.
    #[schema(required = true)]
    pub io: Option<IoDto>,
    /// What the device is and can do; `None` while not connected.
    #[schema(required = true)]
    pub info: Option<ControllerInfoDto>,
    /// The lamp of an LED start light lit for a test; `None` if none is.
    #[schema(required = true)]
    pub test_lamp: Option<LampDto>,
}

impl From<LampDto> for Lamp {
    fn from(lamp: LampDto) -> Lamp {
        match lamp {
            LampDto::Red1 => Lamp::Red(1),
            LampDto::Red2 => Lamp::Red(2),
            LampDto::Red3 => Lamp::Red(3),
            LampDto::Red4 => Lamp::Red(4),
            LampDto::Red5 => Lamp::Red(5),
            LampDto::Green => Lamp::Green,
            LampDto::Yellow => Lamp::Yellow,
            LampDto::Amber1 => Lamp::Amber(1),
            LampDto::Amber2 => Lamp::Amber(2),
            LampDto::Amber3 => Lamp::Amber(3),
        }
    }
}

impl LampDto {
    const ALL: [LampDto; 10] = [
        LampDto::Red1,
        LampDto::Red2,
        LampDto::Red3,
        LampDto::Red4,
        LampDto::Red5,
        LampDto::Green,
        LampDto::Yellow,
        LampDto::Amber1,
        LampDto::Amber2,
        LampDto::Amber3,
    ];

    fn of(lamp: Lamp) -> Option<LampDto> {
        LampDto::ALL
            .into_iter()
            .find(|&test| Lamp::from(test) == lamp)
    }
}

/// What a controller is and can do, as it says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct ControllerInfoDto {
    #[schema(required = true)]
    pub firmware: Option<String>,
    #[schema(required = true)]
    pub inputs: Option<usize>,
    #[schema(required = true)]
    pub outputs: Option<usize>,
    pub features: FeaturesDto,
    /// The device's own id, e.g. an OSRP device's uid.
    #[schema(required = true)]
    pub device_id: Option<String>,
    /// The pins it offers with their names; empty if it names none.
    pub pins: Vec<PinNameDto>,
}

/// A pin a controller offers; see `slotpilot_cc::PinName`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct PinNameDto {
    pub number: u8,
    pub label: String,
    pub input: bool,
    pub output: bool,
}

impl From<slotpilot_cc::PinName> for PinNameDto {
    fn from(pin: slotpilot_cc::PinName) -> Self {
        PinNameDto {
            number: pin.number,
            label: pin.label,
            input: pin.input,
            output: pin.output,
        }
    }
}

impl From<DevicePin> for PinNameDto {
    fn from(pin: DevicePin) -> Self {
        PinNameDto {
            number: pin.number,
            label: pin.label,
            input: pin.input,
            output: pin.output,
        }
    }
}

/// The pins of a device as last seen, for the track profile editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct KnownPinsDto {
    pub device_id: String,
    pub pins: Vec<PinNameDto>,
    /// When the device was connected last, in seconds since the Unix epoch.
    pub seen_at_s: i64,
}

/// What a controller can switch and report; see `slotpilot_cc::Features`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct FeaturesDto {
    pub lane_power: bool,
    pub halts: bool,
    pub start_lights: bool,
    pub own_start_lights: bool,
    pub sectors: bool,
    pub speed_trap: bool,
    pub refuel_points: bool,
    pub chaos: bool,
}

impl From<slotpilot_cc::ControllerInfo> for ControllerInfoDto {
    fn from(info: slotpilot_cc::ControllerInfo) -> Self {
        let features = info.features;
        ControllerInfoDto {
            firmware: info.firmware,
            inputs: info.inputs,
            outputs: info.outputs,
            device_id: info.device_id,
            pins: info.pins.into_iter().map(PinNameDto::from).collect(),
            features: FeaturesDto {
                lane_power: features.lane_power,
                halts: features.halts,
                start_lights: features.start_lights,
                own_start_lights: features.own_start_lights,
                sectors: features.sectors,
                speed_trap: features.speed_trap,
                refuel_points: features.refuel_points,
                chaos: features.chaos,
            },
        }
    }
}

/// The levels of a controller's inputs and outputs: `true` is high; input
/// or output `n` is entry `n - 1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct IoDto {
    pub inputs: Vec<bool>,
    pub outputs: Vec<bool>,
}

/// Why a relay cannot be switched for a test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerTestError {
    /// Only in setup, not while a run is under way or offered for recovery.
    NotInSetup,
    NotConnected,
    UnknownLane,
    /// The lane has no relay in the track profile.
    NoRelay,
}

/// Why a lamp cannot be lit for a test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LampTestError {
    /// Only in setup, not while a run is under way or offered for recovery.
    NotInSetup,
    NotConnected,
    /// The device is no LED start light of the track profile.
    Unsupported,
}

/// Why a backup could not be restored.
#[derive(Debug)]
pub enum RestoreError {
    /// Only in setup, not while a run is under way or offered for recovery.
    NotInSetup,
    Backup(BackupError),
}

impl From<BackupError> for RestoreError {
    fn from(error: BackupError) -> Self {
        RestoreError::Backup(error)
    }
}

impl From<std::io::Error> for RestoreError {
    fn from(error: std::io::Error) -> Self {
        RestoreError::Backup(BackupError::Io(error))
    }
}

/// The messages for one browser, in order: first the status and the
/// snapshot, then every message for all browsers. A browser too slow to
/// take them all misses some; it then gets the current status and snapshot
/// again and goes on with what is sent after them.
pub struct Feed {
    app: App,
    updates: broadcast::Receiver<String>,
    pending: VecDeque<String>,
    missed: u64,
}

impl Feed {
    /// How many messages the browser has missed so far.
    pub fn missed(&self) -> u64 {
        self.missed
    }

    /// The next message, or `None` once nothing more is sent. Safe to
    /// cancel, e.g. in `select!`: no message is lost while waiting.
    pub async fn next(&mut self) -> Option<String> {
        loop {
            if let Some(message) = self.pending.pop_front() {
                return Some(message);
            }
            match self.updates.recv().await {
                Ok(message) => return Some(message),
                Err(RecvError::Lagged(missed)) => {
                    tracing::debug!("a browser missed {missed} messages");
                    self.missed += missed;
                    // What is still queued is older than what follows:
                    // go on with messages sent from now on.
                    let (updates, current) = self.app.current_state(true);
                    self.updates = updates;
                    self.pending.extend(current);
                }
                Err(RecvError::Closed) => return None,
            }
        }
    }
}

/// The first revision of the look: the time of the start in milliseconds
/// since 1970, so that it differs from the last run's.
/// What the sign-up's QR codes carry: the key of the opening (`None` while
/// closed) and the Wi-Fi.
type SignupCodesSeen = (Option<String>, Option<slotpilot_store::Wifi>);

fn first_revision(now: SystemTime) -> u64 {
    now.duration_since(SystemTime::UNIX_EPOCH)
        .map(|since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX / 2))
        .unwrap_or_default()
}

/// How often the race clock of a run under way is written to the journal.
const JOURNAL_CLOCK_EVERY: Duration = Duration::from_secs(1);

/// The ids of the chosen track and race profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    pub track: String,
    pub race: String,
}

impl App {
    pub fn new(session: Session, sim: Simulator, profile_dir: ProfileDir, roster: Roster) -> Self {
        let (updates, _) = broadcast::channel(64);
        let extensions = Extensions::new(profile_dir.root());
        let app = Self {
            session: Arc::new(Mutex::new(session)),
            publishing: Arc::default(),
            sim,
            links: Links::default(),
            profile_dir: Arc::new(profile_dir),
            roster,
            updates,
            profiles_changed: Arc::default(),
            firmware_updating: Arc::default(),
            clock_written: Arc::default(),
            journal_backlog: Arc::default(),
            choices_written: Arc::default(),
            power_switched: Arc::default(),
            drive_switched: Arc::default(),
            latency: Arc::default(),
            sim_points: Arc::new(Mutex::new(vec![0; SIMULATOR_LANES])),
            lights_switched: Arc::default(),
            power_test: Arc::default(),
            speech: Arc::default(),
            status_sent: Arc::default(),
            backup_busy: Arc::default(),
            race_ended: Arc::default(),
            backup_notice: Arc::default(),
            signup_notice: Arc::new(Mutex::new(SignupNotice {
                revision: first_revision(SystemTime::now()),
                ..SignupNotice::default()
            })),
            signup_codes: Arc::default(),
            extensions,
            appearance: Arc::new(Mutex::new(AppearanceNotice {
                revision: first_revision(SystemTime::now()),
                ..AppearanceNotice::default()
            })),
            views_revision: Arc::new(AtomicU64::new(first_revision(SystemTime::now()))),
            presets_revision: Arc::new(AtomicU64::new(first_revision(SystemTime::now()))),
            plugin_logs: PluginLogs::default(),
            podium_series: Arc::default(),
            evening: Arc::default(),
            replay: Arc::default(),
        };
        app.read_track_logos(&mut app.session());
        app.load_speech_settings();
        app.load_appearance();
        app.restore_choices();
        app.refresh_lanes();
        app.find_interrupted_run();
        app.load_evening();
        app
    }

    /// Reads the speech settings from the database.
    fn load_speech_settings(&self) {
        let settings = self.roster.db().speech_settings().unwrap_or_else(|error| {
            tracing::error!("cannot read the speech settings: {error}");
            SpeechSettings::default()
        });
        *self.speech.lock_or_recover() = settings;
    }

    /// What the displays speak.
    pub fn speech_settings(&self) -> SpeechSettings {
        self.speech.lock_or_recover().clone()
    }

    /// Forgets voice `id` wherever it is chosen, once it was removed: its
    /// languages get their default voice again.
    pub fn forget_voice(&self, id: &str) -> Result<(), slotpilot_store::DbError> {
        let mut settings = self.speech_settings();
        let before = settings.voices.len();
        settings.voices.retain(|_, voice| voice != id);
        if settings.voices.len() == before {
            return Ok(());
        }
        self.set_speech_settings(settings)
    }

    /// Changes what the displays speak, keeps it in the database and tells
    /// every browser.
    pub fn set_speech_settings(
        &self,
        settings: SpeechSettings,
    ) -> Result<(), slotpilot_store::DbError> {
        self.roster.db().set_speech_settings(&settings)?;
        *self.speech.lock_or_recover() = settings;
        self.publish();
        Ok(())
    }

    /// The extension packages of the data folder.
    pub fn extensions(&self) -> &Extensions {
        &self.extensions
    }

    /// Reads the theme chosen per area from the database; the look
    /// changes.
    fn load_appearance(&self) {
        let chosen = self.roster.db().appearance().unwrap_or_else(|error| {
            tracing::error!("cannot read the theme chosen per area: {error}");
            Appearance::default()
        });
        let mut notice = self.appearance.lock_or_recover();
        notice.display = chosen.display;
        notice.interface = chosen.interface;
        notice.revision += 1;
    }

    /// The theme chosen per area, with the revision of the look.
    pub fn appearance(&self) -> AppearanceNotice {
        self.appearance.lock_or_recover().clone()
    }

    /// Chooses the theme of each area (`None`: the standard), keeps it in
    /// the database and tells every page. The caller checks that each
    /// theme is there and usable; `check` runs while the choice is held,
    /// so no other change of the choice comes between.
    pub fn set_appearance<E>(
        &self,
        chosen: Appearance,
        check: impl FnOnce(&Appearance) -> Result<(), E>,
    ) -> Result<AppearanceNotice, E>
    where
        E: From<slotpilot_store::DbError>,
    {
        let notice = {
            let mut notice = self.appearance.lock_or_recover();
            check(&chosen)?;
            self.roster.db().set_appearance(&chosen)?;
            notice.display = chosen.display;
            notice.interface = chosen.interface;
            notice.revision += 1;
            notice.clone()
        };
        self.publish_status();
        Ok(notice)
    }

    /// The look changed through the service: a theme was uploaded or
    /// changed. Every page loads it again.
    pub fn themes_changed(&self) {
        self.appearance.lock_or_recover().revision += 1;
        self.publish_status();
    }

    /// The package `id` was deleted: the areas that use one of its themes
    /// (`<id>/<part>`) get the standard, and every page loads the look
    /// again.
    pub fn package_deleted(&self, id: &str) -> Result<(), slotpilot_store::DbError> {
        self.themes_gone(|theme| {
            theme
                .split_once('/')
                .is_some_and(|(package, _)| package == id)
        })
    }

    /// The part `id` (`<package>/<part>`) was removed from its package:
    /// the areas that use it as their theme get the standard, and every
    /// page loads the look again.
    pub fn part_removed(&self, id: &str) -> Result<(), slotpilot_store::DbError> {
        self.themes_gone(|theme| theme == id)
    }

    /// The themes `of_package` says were removed: the areas that use one
    /// get the standard, and every page loads the look again.
    fn themes_gone(
        &self,
        of_package: impl Fn(&str) -> bool,
    ) -> Result<(), slotpilot_store::DbError> {
        {
            let mut notice = self.appearance.lock_or_recover();
            let mut chosen = Appearance {
                display: notice.display.clone(),
                interface: notice.interface.clone(),
            };
            let mut used = false;
            for area in [&mut chosen.display, &mut chosen.interface] {
                if area.as_deref().is_some_and(&of_package) {
                    *area = None;
                    used = true;
                }
            }
            if used {
                self.roster.db().set_appearance(&chosen)?;
                notice.display = chosen.display;
                notice.interface = chosen.interface;
            }
            notice.revision += 1;
        }
        self.publish_status();
        Ok(())
    }

    /// The revision of the race views of packages: what `GET /api/views`
    /// gives changes whenever it changes.
    pub fn views_revision(&self) -> u64 {
        self.views_revision.load(Ordering::SeqCst)
    }

    /// The race views of packages changed through the service: a layout
    /// made, changed or switched on or off, a package uploaded or deleted,
    /// a backup restored. Every display loads them again.
    pub fn views_changed(&self) {
        self.views_revision.fetch_add(1, Ordering::SeqCst);
        self.publish_status();
    }

    /// The revision of the presets of race views: what `GET /api/presets`
    /// gives changes whenever it changes.
    pub fn presets_revision(&self) -> u64 {
        self.presets_revision.load(Ordering::SeqCst)
    }

    /// A preset was made, changed or deleted: every page with the menu
    /// loads the presets again, for those shown there.
    pub fn presets_changed(&self) {
        self.presets_revision.fetch_add(1, Ordering::SeqCst);
        self.publish_status();
    }

    /// The log of each plugin.
    pub fn plugin_logs(&self) -> &PluginLogs {
        &self.plugin_logs
    }

    /// Takes the setup choices kept from the last run of the service.
    fn restore_choices(&self) {
        let stored = match self.roster.db().setup_choices() {
            Ok(Some(stored)) => stored,
            Ok(None) => return,
            Err(error) => {
                tracing::error!("cannot read the setup choices: {error}");
                return;
            }
        };
        let choices: SetupChoices = match serde_json::from_str(&stored) {
            Ok(choices) => choices,
            Err(error) => {
                tracing::error!("the setup choices are broken, ignored: {error}");
                return;
            }
        };
        let entrants = match self.roster.entrants(&choices.entrants, true) {
            Ok(entrants) => entrants,
            Err(error) => {
                tracing::error!("cannot read the chosen drivers: {error:?}");
                Vec::new()
            }
        };
        if let Err(error) = self.session().restore_choices(&choices, entrants) {
            tracing::error!("cannot restore the setup choices: {error:?}");
        }
    }

    /// Writes the setup choices if they changed since they were last
    /// written.
    fn store_choices(&self, choices: SetupChoices) {
        let mut written = self.choices_written.lock_or_recover();
        if written.as_ref() == Some(&choices) {
            return;
        }
        let json = serde_json::to_string(&choices).expect("choices serialize");
        match self.roster.db().set_setup_choices(&json) {
            Ok(()) => *written = Some(choices),
            Err(error) => tracing::error!("cannot write the setup choices: {error}"),
        }
    }

    /// Reads the journal left behind by the last run of the service: a run
    /// that was under way is offered to race control to continue.
    fn find_interrupted_run(&self) {
        let (entries, clock) = {
            let db = self.roster.db();
            (db.journal(), db.journal_clock())
        };
        let (Ok(entries), Ok(clock)) = (entries, clock) else {
            tracing::error!("cannot read the journal of the last run");
            return;
        };
        let parsed: Result<Vec<JournalEntry>, _> = entries
            .iter()
            .map(|entry| serde_json::from_str(entry))
            .collect();
        match parsed {
            Ok(entries) => self.session().offer_recovery(entries, clock),
            Err(error) => {
                tracing::error!("the journal of the last run is broken, ignored: {error}");
                self.store_journal(vec![JournalChange::Clear], None);
            }
        }
        self.publish();
    }

    /// Writes the journal of the run under way: the session's `changes`
    /// and, at most once a second, the race clock (`clock_ms`), so a run
    /// continues from there after a crash; all in one transaction. The
    /// clock is taken with the changes and written after them, so the
    /// clock of a run left never outlives the journal's clearing. Changes
    /// that cannot be written are kept and written first at the next
    /// publish ([`JournalBacklog`]).
    fn store_journal(&self, changes: Vec<JournalChange>, clock_ms: Option<u64>) {
        let clock_ms = clock_ms.filter(|_| {
            let mut written = self.clock_written.lock_or_recover();
            let due = written.is_none_or(|at| at.elapsed() >= JOURNAL_CLOCK_EVERY);
            if due {
                *written = Some(Instant::now());
            }
            due
        });
        let mut backlog = self.journal_backlog.lock_or_recover();
        let held = backlog.held();
        let outcome = backlog.write(changes, clock_ms, |writes| {
            self.roster.db().write_journal(writes)
        });
        match outcome {
            Ok(()) if held > 0 => {
                tracing::info!("the journal is written again, with the {held} changes held");
            }
            Ok(()) => {}
            Err(error) => {
                if clock_ms.is_some() {
                    // Tried again with the changes.
                    *self.clock_written.lock_or_recover() = None;
                }
                let now_held = backlog.held();
                // Once as it begins to fail, not at every publish.
                if held == 0 {
                    tracing::error!(
                        "cannot write the journal, {now_held} changes held to write again: {error}"
                    );
                } else {
                    tracing::debug!(
                        "still cannot write the journal, {now_held} changes held: {error}"
                    );
                }
            }
        }
    }

    /// The profile files, for reading.
    pub fn profile_dir(&self) -> &ProfileDir {
        &self.profile_dir
    }

    /// Changes profile files with `work`, which is told which profiles are
    /// chosen; nothing else can choose or change profiles meanwhile. If it
    /// worked, the session gets the profiles as the files now have them:
    /// at once in setup, else at the next return to setup, since profiles
    /// never change during a race.
    pub fn change_profiles<T, E>(
        &self,
        work: impl FnOnce(&ProfileDir, &Chosen) -> Result<T, E>,
    ) -> Result<T, E> {
        let mut session = self.session();
        let (track, race) = session.chosen_profiles();
        let chosen = Chosen {
            track: track.to_owned(),
            race: race.to_owned(),
        };
        let result = work(&self.profile_dir, &chosen)?;
        self.profiles_changed.store(true, Ordering::SeqCst);
        self.apply_changed_profiles(&mut session);
        // A logo may have changed during a run too.
        self.read_track_logos(&mut session);
        drop(session);
        self.publish();
        Ok(result)
    }

    /// Reads the profile files into the session if they changed and the
    /// session is in setup.
    fn apply_changed_profiles(&self, session: &mut Session) {
        if session.in_setup() && self.profiles_changed.swap(false, Ordering::SeqCst) {
            let profiles = self.profile_dir.load();
            report_problems(&profiles);
            if let Err(error) = session.set_profiles(profiles.tracks, profiles.races) {
                tracing::error!("cannot use the changed profiles: {error:?}");
            }
            self.read_track_logos(session);
        }
    }

    /// Tells the session where the logos of its track profiles are served.
    /// They are files beside the profiles, so this is done whenever those
    /// may have changed, not for each snapshot.
    fn read_track_logos(&self, session: &mut Session) {
        let logos = session.track_ids().into_iter().filter_map(|id| {
            let address = track_logo_url(&self.profile_dir, &id)?;
            Some((id, address))
        });
        session.set_track_logos(logos.collect());
    }

    /// Shows changed logos of track profiles, also during a run: they
    /// decide nothing.
    pub fn track_logos_changed(&self) {
        self.read_track_logos(&mut self.session());
        self.publish();
    }

    /// Where the logo of the chosen track profile is served, with its
    /// version, as the snapshot's `track.logo` gives it; `None` without
    /// one.
    pub fn chosen_track_logo(&self) -> Option<String> {
        let track = self.session().chosen_profiles().0.to_owned();
        track_logo_url(&self.profile_dir, &track)
    }

    /// The data folder: profiles, database, photos and voices.
    pub fn data_dir(&self) -> &Path {
        self.profile_dir.root()
    }

    /// Writes a backup of the data folder with everything to `out`, made
    /// at `now`. Call it holding [`backup_lock`](Self::backup_lock).
    pub fn write_backup<W: Write + Seek>(&self, out: W, now: SystemTime) -> Result<W, BackupError> {
        let copy = self.copy_database()?;
        slotpilot_store::write_backup_of(
            self.data_dir(),
            &copy,
            Content::default(),
            env!("CARGO_PKG_VERSION"),
            &utc_timestamp(now),
            out,
        )
    }

    /// A consistent copy of the database for a backup; the database is
    /// held only while it is copied.
    pub fn copy_database(&self) -> Result<DatabaseCopy, BackupError> {
        let db = self.roster.db();
        DatabaseCopy::take(self.data_dir(), &db)
    }

    /// Held while a backup is written or one is restored.
    pub fn backup_lock(&self) -> MutexGuard<'_, ()> {
        self.backup_busy.lock_or_recover()
    }

    /// Whether a race ended since the last automatic backup that worked.
    pub fn race_ended(&self) -> bool {
        self.race_ended.load(Ordering::SeqCst)
    }

    /// Forgets that a race ended, once an automatic backup worked.
    pub fn forget_race_ended(&self) {
        self.race_ended.store(false, Ordering::SeqCst);
    }

    /// Tells race control about automatic backups, if that changed.
    pub fn set_backup_notice(&self, notice: Option<BackupNotice>) {
        let changed = {
            let mut current = self.backup_notice.lock_or_recover();
            let changed = *current != notice;
            *current = notice;
            changed
        };
        if changed {
            self.publish_status();
        }
    }

    /// Replaces the database, the profiles, the photos and the voices with
    /// those of a checked backup; only in setup. First writes a backup of
    /// what is there into the `backups/` folder of the data folder, and
    /// returns where, relative to the data folder. Afterwards the service
    /// goes on with the restored data: profiles, drivers and cars, lanes,
    /// setup choices, users and their logins.
    pub fn restore(&self, staged: StagedRestore, now: SystemTime) -> Result<PathBuf, RestoreError> {
        let data_dir = self.data_dir().to_path_buf();
        let safety = {
            let mut session = self.session();
            if !session.waits_in_setup() {
                return Err(RestoreError::NotInSetup);
            }
            let mut db = self.roster.db();
            let safety = write_safety_backup(&data_dir, &db, now)?;
            // Close the database file before it is swapped.
            *db = Database::open_in_memory().map_err(BackupError::Database)?;
            let applied = staged.apply(&data_dir);
            let path = data_dir.join(db::FILE_NAME);
            match Database::open(&path) {
                Ok(opened) => *db = opened,
                Err(error) => {
                    tracing::error!("cannot open {}: {error}", path.display());
                    return Err(BackupError::Database(error).into());
                }
            }
            applied?;
            drop(db);
            // Spoken texts may come from voices that are gone now.
            let cache = data_dir.join(crate::speech::CACHE_FOLDER);
            if let Err(error) = fs::remove_dir_all(&cache)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!("cannot clear {}: {error}", cache.display());
            }
            self.profiles_changed.store(false, Ordering::SeqCst);
            let profiles = self.profile_dir.load();
            report_problems(&profiles);
            if let Err(error) = session.set_profiles(profiles.tracks, profiles.races) {
                tracing::error!("cannot use the restored profiles: {error:?}");
            }
            self.read_track_logos(&mut session);
            *self.choices_written.lock_or_recover() = None;
            *self.power_test.lock_or_recover() = None;
            safety
        };
        self.load_speech_settings();
        self.load_appearance();
        self.restore_choices();
        self.load_evening();
        // The packages and whether each is on came with the backup.
        self.views_revision.fetch_add(1, Ordering::SeqCst);
        // So are the presets.
        self.presets_revision.fetch_add(1, Ordering::SeqCst);
        self.refresh_lanes();
        Ok(safety)
    }

    /// Drivers, cars and photos, for the HTTP API.
    pub fn roster(&self) -> &Roster {
        &self.roster
    }

    /// Reads who drives what on each lane, and the drivers chosen for a
    /// race in heats, again and sends it to every browser; after a driver
    /// or car changed.
    pub fn refresh_lanes(&self) {
        match self.roster.lane_entries() {
            Ok(entries) => self.session().set_lane_entries(entries),
            Err(error) => tracing::error!("cannot read the lane assignments: {error}"),
        }
        let wanted = self.session().entrant_ids();
        match self.roster.entrants(&wanted, true) {
            Ok(entrants) => self.session().refresh_entrants(entrants),
            Err(error) => tracing::error!("cannot read the chosen drivers: {error:?}"),
        }
        self.publish();
    }

    /// Chooses the drivers of a race in heats, after checking they exist.
    fn set_entrants(&self, wanted: &[EntrantInput]) -> Result<(), ErrorCode> {
        if !self.session().in_setup() {
            return Err(ErrorCode::NotAllowed);
        }
        let entrants = self
            .roster
            .entrants(wanted, false)
            .map_err(|error| match error {
                EntrantError::UnknownDriver => ErrorCode::UnknownDriver,
                EntrantError::UnknownCar => ErrorCode::UnknownCar,
                EntrantError::Db(error) => {
                    tracing::error!("cannot read the chosen drivers: {error}");
                    ErrorCode::NotAllowed
                }
            })?;
        self.change(|session| session.set_entrants(entrants))
    }

    /// Simulates the car on `lane` passing its next timing point, in turn,
    /// and its speed trap of sensors; nothing on a lane with neither.
    fn sim_sector(&self, lane: usize) -> Result<(), ErrorCode> {
        let (points, trap) = {
            let session = self.session();
            let Some(profile) = session.track().lanes.get(lane) else {
                return Err(ErrorCode::UnknownLane);
            };
            let trap = matches!(
                profile.speed_trap,
                Some(slotpilot_store::SpeedTrap::Sensors { .. })
            );
            (profile.timing_points.len(), trap)
        };
        if points > 0 {
            let point = {
                let mut last = self.sim_points.lock_or_recover();
                let last = last.get_mut(lane).ok_or(ErrorCode::UnknownLane)?;
                *last = *last % points + 1;
                *last
            };
            self.sim.sector(lane, point).map_err(sim_error)?;
        }
        if trap {
            // A short while through the trap, varied by the clock.
            let nanos = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .subsec_nanos();
            let took = Duration::from_millis(60 + u64::from(nanos % 80));
            self.sim.speed_trap(lane, took).map_err(sim_error)?;
        }
        Ok(())
    }

    pub(crate) fn session(&self) -> MutexGuard<'_, Session> {
        // A panic while holding the lock leaves the session usable; keep going.
        self.session.lock_or_recover()
    }

    /// The messages for every browser, as JSON.
    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.updates.subscribe()
    }

    /// What one browser gets: the status and the snapshot, then every
    /// message for all browsers.
    pub fn feed(&self) -> Feed {
        let replaying = self.replay.lock_or_recover().is_some();
        let (updates, pending) = self.current_state(replaying);
        Feed {
            pending: pending.into(),
            updates,
            app: self.clone(),
            missed: 0,
        }
    }

    /// A new subscription to the messages for every browser with the
    /// status, the snapshot and, with `replay`, the replay as they are now:
    /// no publish lies between them, so every message the subscription
    /// brings is newer.
    fn current_state(&self, replay: bool) -> (broadcast::Receiver<String>, Vec<String>) {
        let _turn = self.publishing.lock_or_recover();
        let updates = self.subscribe();
        let mut current = vec![self.status_json(), self.snapshot_json()];
        if replay {
            current.push(self.replay_json());
        }
        (updates, current)
    }

    /// The link to the track controller, for the thread that keeps it.
    /// Set while a firmware update of the OSRP device runs; nothing starts
    /// or resumes meanwhile.
    pub fn firmware_updating(&self) -> Arc<AtomicBool> {
        self.firmware_updating.clone()
    }

    /// The link to the track's main device.
    pub fn link(&self) -> Link {
        self.links.main()
    }

    /// The links to every device of the track, for the threads that keep
    /// them.
    pub fn links(&self) -> &Links {
        &self.links
    }

    /// The name the chosen track profile gives its device `id`.
    pub fn device_name(&self, id: &DeviceId) -> Option<String> {
        self.session()
            .track()
            .devices
            .iter()
            .find(|device| device.id == *id)
            .map(|device| device.name.clone())
    }

    /// The current snapshot as JSON.
    pub fn snapshot_json(&self) -> String {
        let mut snapshot = self.session().snapshot();
        if let Some(podium) = snapshot.podium.as_mut() {
            podium.series = self.podium_series();
        }
        snapshot.evening = self.evening_dto();
        to_json(&ServerMessage::Snapshot(Box::new(snapshot)))
    }

    /// What changes rarely, with the state of the controller connection
    /// and the speech settings.
    fn status(&self) -> Status {
        let links = self.link_statuses();
        let speech = {
            let speech = self.speech.lock_or_recover();
            SpeechDto {
                output: speech.output,
                muted: speech.muted.iter().cloned().collect(),
                short: speech.short.iter().cloned().collect(),
                prepare: speech.prepare,
                voices: speech.voices.clone(),
            }
        };
        let mut status = self.session().status(&links, speech);
        status.backup = *self.backup_notice.lock_or_recover();
        status.signups = *self.signup_notice.lock_or_recover();
        status.appearance = self.appearance();
        status.views_revision = self.views_revision();
        status.presets_revision = self.presets_revision();
        status
    }

    /// Reads whether guests may sign up and how many sign-ups wait, and
    /// sends the status if that changed: after every change of the
    /// sign-ups, and now and then, since the desk closes by itself.
    pub fn refresh_signups(&self) {
        let now = slotpilot_store::unix_seconds(std::time::SystemTime::now());
        let (open, pending, codes) = {
            let db = self.roster().db();
            let (open, codes) = match db.signup_desk() {
                Ok(desk) => {
                    let key = desk.open_key(now).map(str::to_owned);
                    (desk.is_open(now), (key, desk.wifi))
                }
                Err(error) => {
                    tracing::error!("cannot read the sign-up desk: {error}");
                    return;
                }
            };
            if let Err(error) = db.forget_decided_signups(now - slotpilot_store::KEEP_DECIDED_S) {
                tracing::warn!("cannot forget old sign-ups: {error}");
            }
            (open, db.pending_signups().unwrap_or_default(), codes)
        };
        let changed = {
            let mut current = self.signup_notice.lock_or_recover();
            let mut seen = self.signup_codes.lock_or_recover();
            let revision = if seen.as_ref() == Some(&codes) {
                current.revision
            } else {
                current.revision.wrapping_add(1)
            };
            *seen = Some(codes);
            let notice = SignupNotice {
                open,
                pending,
                revision,
            };
            let changed = *current != notice;
            *current = notice;
            changed
        };
        if changed {
            self.publish_status();
        }
    }

    /// Whether device `id` of the track is connected.
    fn connected(&self, id: &DeviceId) -> bool {
        self.links.get(id).is_some_and(|link| link.connected())
    }

    /// Whether a run may start or go on as far as the devices go: the main
    /// device, every device whose failure pauses the race and every device
    /// refused for its wiring is connected (and not under a connector
    /// test), and no device connected with timing inputs still has its
    /// clock matched to the main device's. A device that only warns may be
    /// missing.
    fn devices_ready(&self) -> bool {
        let (track, group) = {
            let session = self.session();
            (session.track().clone(), session.devices().clone())
        };
        track.devices.iter().all(|device| {
            let Some(link) = self.links.get(&device.id) else {
                return false;
            };
            let status = link.status();
            let connected = status.state == DeviceState::Connected;
            let needed = device.main
                || device.on_failure == OnFailure::Pause
                || status.error == Some(ControllerError::Wiring);
            let syncing = connected
                && group.clock(&device.id).0 == DeviceClock::Syncing
                && has_timing_inputs(&track, device.id);
            (!needed || connected) && !syncing
        })
    }

    /// How the connection to each device wanted stands, by its id.
    fn link_statuses(&self) -> Vec<(DeviceId, LinkStatus)> {
        self.links
            .all()
            .into_iter()
            .map(|(id, link)| (id, link.status()))
            .collect()
    }

    /// The current status as JSON.
    pub fn status_json(&self) -> String {
        to_json(&ServerMessage::Status(Box::new(self.status())))
    }

    /// Matches the devices' clocks to the main device's with their
    /// newest clock samples, and sends the status if what it shows of
    /// them changed. Called every 250 ms, also in setup.
    pub fn sync_clocks(&self) {
        let changed = self.session().sync_clocks(Instant::now());
        if changed {
            self.publish_status();
        }
    }

    /// Sends the status to every browser if it changed since it was last
    /// sent.
    fn publish_status(&self) {
        // Held while the status is made and sent, so a status made later
        // is never sent before one made earlier.
        let mut sent = self.status_sent.lock_or_recover();
        let status = self.status_json();
        if sent.as_ref() != Some(&status) {
            let _ = self.updates.send(status.clone());
            *sent = Some(status);
        }
    }

    /// Sends the current snapshot to every browser, after the status if
    /// that changed and followed by the race events since the last one, if
    /// any. Writes the session's journal and results first. One publish at
    /// a time, so all of it follows the session's changes in order.
    pub fn publish(&self) {
        let _turn = self.publishing.lock_or_recover();
        let (
            mut snapshot,
            events,
            results,
            journal,
            commands,
            choices,
            devices,
            counting_down,
            waits,
            run,
            clock,
        ) = {
            let mut session = self.session();
            // A track chosen or changed in setup may name another controller.
            let track = session.track();
            self.links.want(track);
            (
                session.snapshot(),
                session.take_announcements(),
                session.take_result_changes(),
                session.take_journal_changes(),
                session.take_commands(),
                session.setup_choices(),
                session.devices().clone(),
                session.counting_down(),
                session.waits_in_setup(),
                session.run_id(),
                session.journal_clock(),
            )
        };
        if !waits {
            self.end_lamp_tests();
        }
        let power = self.wanted_power(&snapshot, waits);
        self.switch_power(&devices, power);
        self.switch_drive(&devices, wanted_drive(&snapshot, counting_down));
        self.switch_lights();
        self.store_journal(journal, clock);
        let series_choice = choices.series;
        self.store_choices(choices);
        let results = self.missing_results(results);
        let followed = self.follow_evening(run.as_deref(), snapshot.kind, &results);
        let mut next_choice = self.store_results(results, series_choice, &followed.runs);
        if followed.done
            && let Some(choice) = self.assign_evening_series()
        {
            next_choice = Some(choice);
        }
        if let Some(choice) = next_choice {
            // The round chosen has its race: the next goes to the next.
            let choices = {
                let mut session = self.session();
                session.set_series_choice(choice);
                session.setup_choices()
            };
            snapshot.series_choice = choice;
            self.store_choices(choices);
        }
        if let Some(podium) = snapshot.podium.as_mut() {
            podium.series = self.podium_series();
        }
        if self.apply_evening_section() {
            // The next section is set up: the snapshot shows it.
            let choices = {
                let session = self.session();
                snapshot = session.snapshot();
                session.setup_choices()
            };
            self.store_choices(choices);
        }
        snapshot.evening = self.evening_dto();
        self.look_up_track_record();
        self.publish_status();
        let busy = counting_down || !matches!(snapshot.state, RaceStatus::Setup | RaceStatus::Over);
        let _ = self
            .updates
            .send(to_json(&ServerMessage::Snapshot(Box::new(snapshot))));
        if !events.is_empty() {
            let _ = self
                .updates
                .send(to_json(&ServerMessage::Announcements { events }));
        }
        // A run under way, or the start lights, end a replay at once.
        if busy {
            self.end_replay();
        }
        // Last: it holds up nothing the race needs.
        self.log_commands(&commands);
    }

    /// Writes commands that took effect to the log of commands.
    fn log_commands(&self, commands: &[LoggedCommand]) {
        if commands.is_empty() {
            return;
        }
        let db = self.roster.db();
        for command in commands {
            command_log::write(&db, command);
        }
    }

    /// Removes the entries of the log of commands kept longer than
    /// administrators want; called at the start and regularly.
    pub fn expire_command_log(&self) {
        command_log::expire(&self.roster.db());
    }

    /// The track power each lane should get: as the race wants it, or as
    /// switched for a test while in setup.
    fn wanted_power(&self, snapshot: &Snapshot, waits_in_setup: bool) -> Vec<bool> {
        let lanes = snapshot.track.lanes.len();
        let mut test = self.power_test.lock_or_recover();
        if !waits_in_setup || test.as_ref().is_some_and(|t| t.len() != lanes) {
            *test = None;
        }
        test.clone().unwrap_or_else(|| {
            (0..lanes)
                .map(|lane| snapshot.track_power && !snapshot.power_cut.contains(&lane))
                .collect()
        })
    }

    /// Switches the track power of every lane on every device, if it
    /// changed.
    fn switch_power(&self, devices: &DeviceGroup, power: Vec<bool>) {
        let mut switched = self.power_switched.lock_or_recover();
        if switched.as_ref() != Some(&power) {
            devices.set_power(&power);
            *switched = Some(power);
        }
    }

    /// Tells the devices what the cars should do, if it changed.
    fn switch_drive(&self, devices: &DeviceGroup, drive: Drive) {
        let mut switched = self.drive_switched.lock_or_recover();
        if *switched != Some(drive) {
            devices.set_drive(drive);
            *switched = Some(drive);
        }
    }

    /// Shows the start lights on the devices' lamps, if they changed.
    /// Called after every change and, since the lights also change with
    /// time (the countdown, a flashing yellow), every few milliseconds.
    pub fn switch_lights(&self) {
        // Held while asking the session, so a later call never shows
        // older lights.
        let mut switched = self.lights_switched.lock_or_recover();
        let (lights, devices) = {
            let session = self.session();
            (session.lamps(), session.devices().clone())
        };
        if *switched != Some(lights) {
            devices.set_lights(lights);
            *switched = Some(lights);
        }
    }

    /// Whether no run is under way and no start lights count down (an
    /// interrupted run may be offered), so a Bluetooth scan may run.
    pub fn in_setup(&self) -> bool {
        self.session().in_setup()
    }

    /// Whether the session waits in setup, with no run under way, no
    /// start lights counting down and no interrupted run offered.
    pub fn waits_in_setup(&self) -> bool {
        self.session().waits_in_setup()
    }

    /// What the page for testing the track profile shows.
    pub fn diagnostics(&self) -> Diagnostics {
        let (snapshot, track, group, waits, relays) = {
            let session = self.session();
            // The devices of the lanes' relays.
            let relays: Vec<DeviceId> = session
                .track()
                .lanes
                .iter()
                .filter_map(|lane| lane.power.map(|pin| pin.device))
                .collect();
            (
                session.snapshot(),
                session.track().clone(),
                session.devices().clone(),
                session.waits_in_setup(),
                relays,
            )
        };
        let switchable = relays.iter().any(|device| self.connected(device));
        let lanes = snapshot.track.lanes.len();
        let power = self
            .power_switched
            .lock_or_recover()
            .clone()
            .filter(|power| power.len() == lanes)
            .unwrap_or_else(|| vec![snapshot.track_power; lanes]);
        // One lock for both: a second in the same expression would wait
        // for the first forever.
        let (latency, latency_on) = {
            let latency = self.latency.lock_or_recover();
            (latency.report(), latency.is_on())
        };
        let can_test_lamps = waits
            && self
                .links
                .all()
                .iter()
                .any(|(_, link)| link.leds().is_some());
        Diagnostics {
            can_test_lamps,
            track: ProfileRef {
                id: snapshot.track.id.clone(),
                name: snapshot.track.name.clone(),
            },
            devices: device_list(&track, &self.link_statuses(), &group)
                .into_iter()
                .map(|device| {
                    let controller = group
                        .controller(&device.id)
                        .filter(|_| device.state == DeviceState::Connected);
                    let leds = self.links.get(&device.id).and_then(|link| link.leds());
                    DeviceDiagnosticsDto {
                        test_lamp: leds
                            .and_then(|leds| leds.shown_lamp())
                            .and_then(LampDto::of),
                        clock_ms: controller
                            .filter(|_| device.clock != DeviceClock::None)
                            .map(|controller| controller.now().as_millis()),
                        info: controller.map(|controller| controller.info().into()),
                        io: controller
                            .and_then(|controller| controller.io())
                            .map(|io| IoDto {
                                inputs: io.inputs,
                                outputs: io.outputs,
                            }),
                        device,
                    }
                })
                .collect(),
            power,
            can_switch: switchable && waits,
            latency,
            latency_on,
        }
    }

    /// Switches measuring how long passes take to show on or off.
    pub fn set_latency(&self, on: bool) {
        self.latency.lock_or_recover().set_on(on);
        tracing::info!(
            "measuring how long passes take to show switched {}",
            if on { "on" } else { "off" }
        );
    }

    /// Forgets how long passes took to show, e.g. to start afresh.
    pub fn clear_latency(&self) {
        self.latency.lock_or_recover().clear();
    }

    /// A browser drew the snapshot of probe `id`: measures and logs how
    /// long its pass took to show there.
    fn probe_ack(&self, id: u64, display: &str) {
        let Some(measured) = self
            .latency
            .lock_or_recover()
            .ack(id, display, Instant::now())
        else {
            return;
        };
        let Measurement {
            display,
            lane,
            controller_ms,
            service_ms,
            round_trip_ms,
            total_ms,
        } = measured;
        let text = format!(
            "{display}: pass of lane {} shown within {total_ms} ms \
             (controller {controller_ms}, service {service_ms}, browser round trip {round_trip_ms})",
            lane + 1
        );
        if Duration::from_millis(total_ms) > latency::LIMIT {
            tracing::warn!("{text}, over {} ms", latency::LIMIT.as_millis());
        } else {
            tracing::debug!("{text}");
        }
    }

    /// Switches the relay of `lane` (counting from 0) on or off, to test
    /// the wiring; only in setup. The race takes the power back when it
    /// leaves setup.
    pub fn set_lane_power(&self, lane: usize, on: bool) -> Result<(), PowerTestError> {
        {
            let session = self.session();
            let relay = session.track().lanes.get(lane).map(|lane| lane.power);
            if !session.waits_in_setup() {
                return Err(PowerTestError::NotInSetup);
            }
            // The device that switches the lane's relay.
            let device = relay
                .flatten()
                .map_or(session.track().main_device().id, |pin| pin.device);
            if !self.connected(&device) {
                return Err(PowerTestError::NotConnected);
            }
            match relay {
                None => return Err(PowerTestError::UnknownLane),
                Some(None) => return Err(PowerTestError::NoRelay),
                Some(Some(_)) => {}
            }
            let lanes = session.track().lanes.len();
            let mut test = self.power_test.lock_or_recover();
            let current = test
                .clone()
                .or_else(|| self.power_switched.lock_or_recover().clone())
                .filter(|power| power.len() == lanes)
                .unwrap_or_else(|| vec![true; lanes]);
            let mut power = current;
            power[lane] = on;
            *test = Some(power);
        }
        self.publish();
        Ok(())
    }

    /// Lights `lamp` of the LED start light `device` alone, to test which
    /// LEDs it has, or ends that (`None`: all dark); only in setup. Leaving
    /// setup ends it.
    pub fn test_lamp(&self, device: &DeviceId, lamp: Option<LampDto>) -> Result<(), LampTestError> {
        // Held until the lamp is lit: no start comes between.
        let session = self.session();
        if !session
            .track()
            .devices
            .iter()
            .any(|wanted| wanted.id == *device && wanted.connection.is_led_light())
        {
            return Err(LampTestError::Unsupported);
        }
        if !session.waits_in_setup() {
            return Err(LampTestError::NotInSetup);
        }
        let leds = self
            .links
            .get(device)
            .and_then(|link| link.leds())
            .ok_or(LampTestError::NotConnected)?;
        leds.show_lamp(lamp.map(Lamp::from));
        Ok(())
    }

    /// Ends the tests of every LED start light's lamps.
    fn end_lamp_tests(&self) {
        for (_, link) in self.links.all() {
            if let Some(leds) = link.leds() {
                leds.show_lamp(None);
            }
        }
    }

    /// The run under way, or just over, as its result so far with its race
    /// events, and the run's id; `None` in setup.
    /// The id of the run the session holds, under way or just over.
    pub fn run_id(&self) -> Option<String> {
        self.session().run_id()
    }

    pub fn run_result(&self) -> Option<(String, slotpilot_store::RaceResult)> {
        self.session().run_result()
    }

    /// The results to save or delete, with those a replay of the journal
    /// rebuilt to be saved only where missing or out of date: saved if
    /// their run has none of their kind and heat, or one whose penalties or
    /// corrections differ (the only changes that save a result again: one
    /// journaled before the service stopped but not saved; the journal is
    /// written first, so the rebuilt one is never older), else left out.
    /// Only those are compared, since a replay may time events a
    /// millisecond apart from the run.
    fn missing_results(&self, changes: Vec<ResultChange>) -> Vec<ResultChange> {
        if !changes
            .iter()
            .any(|change| matches!(change, ResultChange::SaveIfMissing { .. }))
        {
            return changes;
        }
        let db = self.roster.db();
        changes
            .into_iter()
            .filter_map(|change| {
                let ResultChange::SaveIfMissing { run, result } = change else {
                    return Some(change);
                };
                match db.run_results(&run) {
                    Ok(saved) => {
                        let stored = saved.iter().find(|saved| {
                            saved.result.kind == result.kind && saved.result.heat == result.heat
                        });
                        match stored {
                            None => tracing::warn!("saving a result of run {run} that was lost"),
                            Some(stored)
                                if changes_after_saving(&stored.result)
                                    != changes_after_saving(&result) =>
                            {
                                tracing::warn!(
                                    "saving a result of run {run} again whose change was lost"
                                );
                            }
                            Some(_) => return None,
                        }
                        Some(ResultChange::Save { run, result })
                    }
                    Err(error) => {
                        tracing::error!("cannot read the results of run {run}: {error}");
                        None
                    }
                }
            })
            .collect()
    }

    /// Saves finished results and deletes those of runs thrown away. A
    /// result that counts for a series goes to the series and round race
    /// control chose (`series`); the choice that follows, if it changed,
    /// is answered.
    fn store_results(
        &self,
        changes: Vec<ResultChange>,
        mut series: Option<SeriesChoice>,
        evening_runs: &[String],
    ) -> Option<Option<SeriesChoice>> {
        if changes.is_empty() {
            return None;
        }
        let before = series;
        let db = self.roster.db();
        let mut failed = Vec::new();
        for change in changes {
            let outcome = match &change {
                ResultChange::Save { run, result } => {
                    if matches!(result.kind, ResultKind::Race | ResultKind::Meeting) {
                        self.race_ended.store(true, Ordering::SeqCst);
                    }
                    db.save_or_replace_result(run, result).map(|id| {
                        // A run of an evening goes to a series only as its
                        // final race or the qualifying before it.
                        if let Some(choice) = series
                            && !evening_runs.contains(run)
                        {
                            series = crate::series_api::assign_chosen(&db, choice, id, result);
                        }
                    })
                }
                ResultChange::Forget { run } => db.delete_run(run).map(drop),
                ResultChange::Name { run, name } => match db.set_run_name(run, Some(name)) {
                    Ok(_) => Ok(()),
                    Err(error) => {
                        tracing::error!("cannot name run {run}: {error:?}");
                        Ok(())
                    }
                },
                // Resolved before by `missing_results`.
                ResultChange::SaveIfMissing { .. } => Ok(()),
            };
            if let Err(error) = outcome {
                tracing::error!("cannot save a result: {error}");
                if let ResultChange::Save { run, result } = change {
                    let heat = result.heat.as_ref().map(|heat| heat.number - 1);
                    failed.push((run, heat));
                }
            }
        }
        drop(db);
        if !failed.is_empty() {
            // Tried again at the next publish while the run is here.
            let mut session = self.session();
            for (run, heat) in failed {
                session.result_not_saved(&run, heat);
            }
        }
        (series != before).then_some(series)
    }

    /// Assigns saved result `result` to a round of `series`, as
    /// [`slotpilot_store::Database::assign_result`] does: the place a race
    /// evening uses to assign its final and the qualifying before it.
    pub fn assign_to_series(
        &self,
        series: slotpilot_store::SeriesId,
        round: Option<slotpilot_store::RoundId>,
        result: slotpilot_store::ResultId,
    ) -> Result<slotpilot_store::RoundId, slotpilot_store::SeriesError> {
        let round = self.roster.db().assign_result(series, round, result)?;
        self.publish();
        Ok(round)
    }

    /// The series and round the results saved go to, if chosen.
    pub fn series_choice(&self) -> Option<SeriesChoice> {
        self.session().series_choice()
    }

    /// Chooses the series and round the results saved go to, or none.
    pub fn set_series_choice(&self, choice: Option<SeriesChoice>) {
        self.session().set_series_choice(choice);
        self.publish();
    }

    /// The table of the series the run on the winner screen counts for,
    /// worked out again only when the run or the results changed.
    fn podium_series(&self) -> Option<PodiumSeriesDto> {
        let run = self.session().run_id()?;
        let db = self.roster.db();
        let stamp = db.results_stamp();
        let mut kept = self.podium_series.lock_or_recover();
        if let Some((held, held_stamp, table)) = kept.as_ref()
            && *held == run
            && *held_stamp == stamp
        {
            return table.clone();
        }
        let table = crate::series_api::podium_series(&db, &run);
        *kept = Some((run, stamp, table.clone()));
        table
    }

    /// Tells the session the track record of the chosen track profile if
    /// it asks: after a result was saved or another track chosen.
    fn look_up_track_record(&self) {
        let Some(track) = self.session().wants_track_record().map(str::to_owned) else {
            return;
        };
        let record = match self.roster.db().results() {
            Ok(results) => slotpilot_store::track_record(&results, &track)
                .map(|seconds| (seconds * 1_000.0).round() as u64),
            Err(error) => {
                tracing::error!("cannot read the results for the track record: {error}");
                None
            }
        };
        self.session().set_track_record(&track, record);
    }

    /// Lets time pass, e.g. for the end of a time race, and publishes the
    /// result; called regularly while something runs.
    pub fn tick(&self) {
        self.session().tick();
        self.publish();
    }

    /// Whether a race is running or paused, so its clock should be shown
    /// live, or the start lights count down.
    pub fn is_live(&self) -> bool {
        let session = self.session();
        session.counting_down()
            || matches!(
                session.snapshot().state,
                RaceStatus::Running | RaceStatus::Paused
            )
    }

    /// A saved result as the race views replay it, with its run's other
    /// results (the heats of a race in heats) and the drivers, cars, teams
    /// and lanes as known now; `unknown_result` without such a result,
    /// `nothing_to_replay` for an overall result without its heats.
    pub fn replay_of(&self, id: i64) -> Result<Replay, ErrorCode> {
        let (chosen, run) = {
            let db = self.roster.db();
            let chosen = db
                .result(slotpilot_store::ResultId(id))
                .map_err(|error| {
                    tracing::error!("cannot read result {id} for a replay: {error}");
                    ErrorCode::NotAllowed
                })?
                .ok_or(ErrorCode::UnknownResult)?;
            let run = db.run_results(&chosen.run).unwrap_or_else(|error| {
                tracing::error!("cannot read the run of result {id} for a replay: {error}");
                Vec::new()
            });
            (chosen, run)
        };
        let track = &chosen.result.track.id;
        let lanes = self
            .session()
            .track_profile(track)
            .map(|profile| {
                profile
                    .lanes
                    .iter()
                    .map(|lane| KnownLane {
                        name: lane.name.clone(),
                        color: lane.color.clone(),
                        length_cm: lane.length_cm,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut known = Known {
            lanes,
            logo: track_logo_url(&self.profile_dir, track),
            ..Known::default()
        };
        // An imported result's ids are another installation's.
        if !chosen.imported {
            let results = run
                .iter()
                .map(|saved| &saved.result)
                .chain(std::iter::once(&chosen.result));
            let (drivers, cars, teams) = people_of(results);
            let db = self.roster.db();
            known.drivers = drivers
                .into_iter()
                .filter_map(|id| db.driver(DriverId(id)).ok().flatten())
                .map(|driver| self.roster.driver_ref(&driver))
                .collect();
            known.cars = cars
                .into_iter()
                .filter_map(|id| db.car(CarId(id)).ok().flatten())
                .map(|car| CarRef {
                    id: car.id.0,
                    name: car.name.clone(),
                    scale: car.scale,
                    photo: self.roster.car_photo(car.id),
                })
                .collect();
            known.teams = teams
                .into_iter()
                .filter_map(|id| db.team(TeamId(id)).ok().flatten())
                .map(|team| self.roster.team_ref(&team))
                .collect();
        }
        let run = if run.iter().any(|saved| saved.id == chosen.id) {
            run
        } else {
            vec![chosen.clone()]
        };
        Replay::new(&chosen, &run, known).ok_or(ErrorCode::NothingToReplay)
    }

    /// What a display replays for itself as result `id`: the sample race
    /// for 0 ([`sample::SAMPLE_RESULT`], which no saved result has), else
    /// the saved result ([`App::replay_of`]).
    pub fn own_replay(&self, id: i64) -> Result<Arc<Replay>, ErrorCode> {
        if id == sample::SAMPLE_RESULT {
            return Ok(sample::replay());
        }
        self.replay_of(id).map(Arc::new)
    }

    /// Plays saved result `id` on every display from its beginning, while
    /// no run is under way.
    fn start_replay(&self, id: i64) -> Result<(), ErrorCode> {
        if !self.replay_may_run() {
            return Err(ErrorCode::NotAllowed);
        }
        let replay = self.replay_of(id)?;
        let player = ReplayPlayer::new(Arc::new(replay), Instant::now());
        *self.replay.lock_or_recover() = Some(player);
        self.send_replay(Vec::new());
        Ok(())
    }

    /// Whether a replay may play on every display: no run under way and no
    /// start lights counting down.
    fn replay_may_run(&self) -> bool {
        let session = self.session();
        !session.counting_down()
            && matches!(
                session.snapshot().state,
                RaceStatus::Setup | RaceStatus::Over
            )
    }

    /// Steers the replay on every display; `not_allowed` without one.
    fn control_replay(&self, change: ReplayChange) -> Result<(), ErrorCode> {
        {
            let mut replay = self.replay.lock_or_recover();
            let player = replay.as_mut().ok_or(ErrorCode::NotAllowed)?;
            player.change(change, Instant::now())?;
        }
        self.send_replay(Vec::new());
        Ok(())
    }

    /// Ends the replay on every display, if one plays.
    fn end_replay(&self) {
        let ended = self.replay.lock_or_recover().take().is_some();
        if ended {
            let _ = self.updates.send(self.replay_json());
        }
    }

    /// Moves the replay on every display on, sends it with what it
    /// announces, and ends it once it has played to its end. Called ten
    /// times a second.
    pub fn tick_replay(&self) {
        let (events, over) = {
            let mut replay = self.replay.lock_or_recover();
            let Some(player) = replay.as_mut() else {
                return;
            };
            if player.paused() {
                return;
            }
            let events = player.advance(Instant::now());
            (events, player.at_end())
        };
        self.send_replay(events);
        if over {
            self.end_replay();
        }
    }

    /// Sends the replay on every display with `events`, what it announced
    /// since the last message.
    fn send_replay(&self, events: Vec<crate::protocol::AnnouncementDto>) {
        let replay = self
            .replay
            .lock_or_recover()
            .as_ref()
            .map(|player| Box::new(player.dto(ReplayScope::All, events)));
        let _ = self
            .updates
            .send(to_json(&ServerMessage::Replay { replay }));
    }

    /// The replay on every display as JSON, `null` without one.
    pub fn replay_json(&self) -> String {
        let replay = self
            .replay
            .lock_or_recover()
            .as_ref()
            .map(|player| Box::new(player.dto(ReplayScope::All, Vec::new())));
        to_json(&ServerMessage::Replay { replay })
    }

    /// Hands a track event of the main device to the race.
    #[cfg(test)]
    pub(crate) fn main_event(&self, event: TrackEvent) {
        let device = self.session().track().main_device().id;
        self.track_event(DeviceEvent {
            device: &device,
            event,
        });
    }

    /// Hands a device's track event to the race, its times put on the
    /// main device's clock.
    pub fn track_event(&self, DeviceEvent { device, event }: DeviceEvent) {
        let received = Instant::now();
        let pass = {
            let mut session = self.session();
            let event = session.devices().race_event(device, event);
            // The controller clock of its latest answer, which brought it.
            let now = session.devices().now();
            session.device_event(device, event);
            let pass = match event {
                TrackEvent::Pass { lane, at } => Some((lane, now.since(at).unwrap_or_default())),
                _ => None,
            };
            (pass, session.take_resume_due())
        };
        let (pass, resume_due) = pass;
        if resume_due {
            self.resume_after_chaos_switches();
        }
        self.publish();
        if let Some((lane, age)) = pass {
            let id = {
                let mut latency = self.latency.lock_or_recover();
                latency
                    .is_on()
                    .then(|| latency.probe(lane, age, received, Instant::now()))
            };
            if let Some(id) = id {
                let _ = self.updates.send(to_json(&ServerMessage::Probe { id }));
            }
        }
    }

    /// Resumes once the last chaos switch is off after a pause a switch
    /// made, with the checks of race control's `resume`: not while a
    /// firmware update runs or a needed device is missing or matching its
    /// clock. Else the race stays paused, and race control sees why and
    /// resumes once it can.
    fn resume_after_chaos_switches(&self) {
        if self.firmware_updating.load(Ordering::SeqCst) {
            tracing::warn!("the chaos switches are off, but a firmware update runs: still paused");
            return;
        }
        if !self.devices_ready() {
            tracing::warn!("the chaos switches are off, but a device is not ready: still paused");
            return;
        }
        if let Err(error) = self.session().command(Command::Resume) {
            tracing::debug!("the chaos switches are off, but no resume: {error:?}");
        }
    }

    /// Handles a message from the browser of `sender`.
    pub fn handle(&self, text: &str, sender: impl Into<Sender>) -> Result<(), ErrorCode> {
        let message: ClientMessage = serde_json::from_str(text).map_err(|error| {
            tracing::debug!("unreadable message from a browser: {error}");
            ErrorCode::BadMessage
        })?;
        self.command(message, sender)
    }

    /// Runs `message`, read already, for `sender`: over the WebSocket and
    /// `POST /api/commands`. What changes a run is kept in the log of
    /// commands with the sender's name.
    pub fn command(
        &self,
        message: ClientMessage,
        sender: impl Into<Sender>,
    ) -> Result<(), ErrorCode> {
        let sender = sender.into();
        let outcome = self.dispatch(message.clone(), &sender);
        log_message(&message, sender.role, outcome);
        outcome
    }

    fn dispatch(&self, message: ClientMessage, sender: &Sender) -> Result<(), ErrorCode> {
        if sender.role < required_role(&message) {
            return Err(ErrorCode::Unauthorized);
        }
        let simulated = matches!(
            message,
            ClientMessage::SimPass { .. }
                | ClientMessage::SimLeave { .. }
                | ClientMessage::SimRefuelEnter { .. }
                | ClientMessage::SimRefuelExit { .. }
                | ClientMessage::SimSector { .. }
                | ClientMessage::SimChaos { .. }
        );
        if simulated && !self.link().simulated() {
            return Err(ErrorCode::NotSimulated);
        }
        // The device answers nothing else while it checks a new image.
        if matches!(message, ClientMessage::Start { .. } | ClientMessage::Resume)
            && self.firmware_updating.load(Ordering::SeqCst)
        {
            return Err(ErrorCode::UpdateRunning);
        }
        if matches!(message, ClientMessage::Start { .. } | ClientMessage::Resume)
            && !self.devices_ready()
        {
            return Err(ErrorCode::NotConnected);
        }
        // Changes a run, as the sender's command.
        let change_run = |action, change: &dyn Fn(&mut Session) -> Result<(), SessionError>| {
            self.change(|session| session.given_by(sender.giver.clone(), action, change))
        };
        let (action, command) = match message {
            ClientMessage::ReplayStart { result } => return self.start_replay(result),
            ClientMessage::ReplayControl {
                speed,
                paused,
                at_ms,
            } => {
                return self.control_replay(ReplayChange {
                    speed,
                    paused,
                    at_ms,
                });
            }
            ClientMessage::ReplayStop => {
                self.end_replay();
                return Ok(());
            }
            ClientMessage::ProbeAck { id, display } => {
                self.probe_ack(id, &display);
                return Ok(());
            }
            ClientMessage::SimPass { lane } => {
                if let Some(point) = self.sim_points.lock_or_recover().get_mut(lane) {
                    *point = 0;
                }
                // The pass comes back as a track event, which publishes it.
                return self.sim.pass(lane).map_err(sim_error);
            }
            ClientMessage::SimSector { lane } => return self.sim_sector(lane),
            ClientMessage::SimLeave { lane } => {
                return self.sim.leave(lane).map_err(sim_error);
            }
            ClientMessage::SimRefuelEnter { lane } => {
                return self.sim.refuel_enter(lane).map_err(sim_error);
            }
            ClientMessage::SimRefuelExit { lane } => {
                return self.sim.refuel_exit(lane).map_err(sim_error);
            }
            ClientMessage::SimChaos { lane } => {
                // A switch in the track profile toggles: on, or off again.
                let switch_on = self.session().chaos_switch_toggled(lane);
                return match switch_on {
                    Some(on) => self.sim.chaos_switch(lane, on),
                    None => self.sim.chaos(lane),
                }
                .map_err(sim_error);
            }
            ClientMessage::GivePenalty {
                lane,
                heat,
                penalty,
                name,
            } => {
                return change_run(CommandAction::GivePenalty, &|session| {
                    session.give_penalty(lane, heat, penalty, name.clone())
                });
            }
            ClientMessage::RevokePenalty { heat, id } => {
                return change_run(CommandAction::RevokePenalty, &|session| {
                    session.revoke_penalty(heat, id)
                });
            }
            ClientMessage::Correct {
                lane,
                heat,
                correction,
            } => {
                return change_run(CommandAction::Correct, &|session| {
                    session.correct(lane, heat, correction)
                });
            }
            ClientMessage::RevokeCorrection { heat, id } => {
                return change_run(CommandAction::RevokeCorrection, &|session| {
                    session.revoke_correction(heat, id)
                });
            }
            ClientMessage::SelectTrack { id } => {
                return self.change(|session| session.select_track(&id));
            }
            ClientMessage::SelectRace { id } => {
                return self.change(|session| session.select_race(&id));
            }
            ClientMessage::ReloadProfiles => {
                if !self.session().in_setup() {
                    return Err(ErrorCode::NotAllowed);
                }
                let profiles = self.profile_dir.load();
                report_problems(&profiles);
                return self.change(|session| {
                    session.set_profiles(profiles.tracks, profiles.races)?;
                    self.read_track_logos(session);
                    Ok(())
                });
            }
            ClientMessage::AssignLane {
                lane,
                driver,
                car,
                team,
                co_drivers,
            } => {
                if !self.session().in_setup() {
                    return Err(ErrorCode::NotAllowed);
                }
                let assignment = LaneAssignment {
                    driver: driver.map(DriverId),
                    car: car.map(CarId),
                    team: team.map(TeamId),
                    co_drivers: co_drivers.into_iter().map(DriverId).collect(),
                };
                self.roster
                    .db()
                    .set_lane_assignment(lane, &assignment)
                    .map_err(assign_error)?;
                self.refresh_lanes();
                return Ok(());
            }
            ClientMessage::SelectKind { kind } => {
                return self.change(|session| session.select_kind(kind));
            }
            ClientMessage::ChangeDriver { lane, driver } => {
                return change_run(CommandAction::ChangeDriver, &|session| {
                    session.change_driver(lane, driver)
                });
            }
            ClientMessage::SetMini { mini } => {
                return self.change(|session| session.set_mini(mini));
            }
            ClientMessage::SetEntrants { entrants } => return self.set_entrants(&entrants),
            ClientMessage::SetStartOrder { order } => {
                return self.change(|session| session.set_start_order(order));
            }
            ClientMessage::DrawStartOrder => {
                return self.change(Session::draw_start_order);
            }
            ClientMessage::RecoverRun => {
                return change_run(CommandAction::RecoverRun, &Session::recover);
            }
            ClientMessage::DiscardRecovery => {
                return change_run(CommandAction::DiscardRecovery, &Session::discard_recovery);
            }
            // Only leaves a run that is over: nothing to log.
            ClientMessage::BackToSetup => {
                return self.change(|session| session.command(Command::BackToSetup));
            }
            ClientMessage::DiscardHeat => (CommandAction::DiscardHeat, Command::DiscardHeat),
            ClientMessage::EndRun => (CommandAction::EndRun, Command::EndRun),
            ClientMessage::Start { name } => {
                let name = checked_run_name(name.as_deref()).map_err(|_| ErrorCode::Invalid)?;
                return change_run(CommandAction::Start, &|session| {
                    // Its own name wins and stays the name of the next run;
                    // without one, the name of the next run names it.
                    let before = name.clone().map(|name| session.name_next_run(Some(name)));
                    let started = session.command(Command::Start);
                    if let (Err(_), Some(before)) = (&started, before) {
                        session.name_next_run(before);
                    }
                    started
                });
            }
            ClientMessage::NameNextRun { name } => {
                let name = checked_run_name(name.as_deref()).map_err(|_| ErrorCode::Invalid)?;
                return self.change(|session| {
                    session.name_next_run(name);
                    Ok(())
                });
            }
            ClientMessage::Pause => (CommandAction::Pause, Command::Pause),
            ClientMessage::Chaos => (CommandAction::Chaos, Command::Pause),
            ClientMessage::Resume => (CommandAction::Resume, Command::Resume),
            ClientMessage::End => (CommandAction::End, Command::End),
            ClientMessage::Discard => (CommandAction::Discard, Command::Discard),
            ClientMessage::Restart => (CommandAction::Restart, Command::Restart),
            ClientMessage::Weather { rain } => (CommandAction::Weather, Command::Weather { rain }),
        };
        change_run(action, &|session| session.command(command))
    }

    /// The connection to device `device` of the track broke: losing the
    /// main device or one whose profile says so pauses what runs, as race
    /// control would; losing another is logged and shown.
    pub fn device_lost(&self, device: &DeviceId) {
        {
            let mut session = self.session();
            let at = session.now();
            session.device_lost(device, at);
        }
        self.publish();
    }

    /// Keeps the pins a connected device names, and with `track` that this
    /// track profile uses it, so the track profile editor can name the
    /// pins while the device is away. Controllers without an id or names
    /// change nothing.
    pub fn remember_pins(&self, info: &slotpilot_cc::ControllerInfo, track: Option<&str>) {
        let Some(device_id) = &info.device_id else {
            return;
        };
        if info.pins.is_empty() {
            return;
        }
        let pins: Vec<DevicePin> = info
            .pins
            .iter()
            .map(|pin| DevicePin {
                number: pin.number,
                label: pin.label.clone(),
                input: pin.input,
                output: pin.output,
            })
            .collect();
        let seen_at_s = crate::auth::unix_now();
        if let Err(error) = self
            .roster
            .db()
            .remember_device_pins(device_id, &pins, seen_at_s, track)
        {
            tracing::warn!(%error, device_id, "could not keep the pins of the device");
        }
    }

    /// Keeps that device `profile_device` of the track profile `track`
    /// connected to the device `info` names by its own id, if it has one.
    fn remember_track_device(
        &self,
        info: &slotpilot_cc::ControllerInfo,
        track: &str,
        profile_device: DeviceId,
    ) {
        let Some(device_id) = &info.device_id else {
            return;
        };
        if let Err(error) = self
            .roster
            .db()
            .remember_track_device(track, profile_device, device_id)
        {
            tracing::warn!(%error, device_id, "could not keep the device of the track");
        }
    }

    /// The pins, as last seen, of the device that device `device` of the
    /// track profile `track` connected to last; else of the device with
    /// the own id `device`; else of the device the track profile's main
    /// device connected to last.
    pub fn known_pins(&self, track: Option<&str>, device: Option<&str>) -> Option<KnownPinsDto> {
        let db = self.roster.db();
        let of_profile = || {
            let profile_device = DeviceId::new(device?)?;
            db.track_profile_device(track?, profile_device).ok()?
        };
        let device_id = match (of_profile(), device) {
            (Some(id), _) => id,
            (None, Some(id)) => id.to_owned(),
            (None, None) => db.track_device(track?).ok()??,
        };
        let known = db.device_pins(&device_id).ok()??;
        Some(KnownPinsDto {
            device_id: known.device_id,
            pins: known.pins.into_iter().map(PinNameDto::from).collect(),
            seen_at_s: known.seen_at_s,
        })
    }

    /// Applies `change` to the session and, if it worked, publishes the result.
    fn change(
        &self,
        change: impl FnOnce(&mut Session) -> Result<(), SessionError>,
    ) -> Result<(), ErrorCode> {
        let mut session = self.session();
        change(&mut session).map_err(error_code)?;
        // Back in setup, e.g. after a discarded race: profiles changed
        // meanwhile apply now.
        self.apply_changed_profiles(&mut session);
        drop(session);
        self.publish();
        Ok(())
    }
}

impl Target for App {
    fn attach(&self, device: &DeviceId, controller: Arc<dyn Controller>) {
        let info = controller.info();
        let (track, main) = {
            let mut session = self.session();
            if !session.attach_device(*device, controller) {
                return;
            }
            let main = session.track().main_device().id == *device;
            (session.track().id.clone(), main)
        };
        self.remember_pins(&info, main.then_some(track.as_str()));
        self.remember_track_device(&info, &track, *device);
        // The new controller does not know the power switched or the
        // lights shown before.
        *self.power_switched.lock_or_recover() = None;
        *self.drive_switched.lock_or_recover() = None;
        *self.lights_switched.lock_or_recover() = None;
        self.publish();
    }

    fn event(&self, device: &DeviceId, event: TrackEvent) {
        self.track_event(DeviceEvent { device, event });
    }

    fn lost(&self, device: &DeviceId) {
        self.device_lost(device);
    }

    fn detach(&self, device: &DeviceId) {
        self.session().detach_device(device);
        self.publish();
    }

    fn changed(&self) {
        self.publish();
    }
}

/// Writes a backup of `data_dir`, whose database is open as `db`.
fn backup_to<W: Write + Seek>(
    data_dir: &Path,
    db: &Database,
    out: W,
    now: SystemTime,
) -> Result<W, BackupError> {
    slotpilot_store::write_backup(
        data_dir,
        db,
        env!("CARGO_PKG_VERSION"),
        &utc_timestamp(now),
        out,
    )
}

/// Writes a backup of `data_dir` into its `backups/` folder, named after
/// `now`, and returns its path relative to `data_dir`.
fn write_safety_backup(
    data_dir: &Path,
    db: &Database,
    now: SystemTime,
) -> Result<PathBuf, BackupError> {
    let folder = data_dir.join(BACKUPS_FOLDER);
    let stamp: String = utc_timestamp(now)
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let mut file = AtomicFile::create_private_in(&folder, ".backup-")?;
    backup_to(data_dir, db, file.file_mut(), now)?;
    let mut number = 1;
    loop {
        let name = if number == 1 {
            format!("before-restore-{stamp}.zip")
        } else {
            format!("before-restore-{stamp}-{number}.zip")
        };
        match file.commit_new(&folder.join(&name)) {
            Ok(()) => return Ok(Path::new(BACKUPS_FOLDER).join(name)),
            Err(refused) if refused.error.kind() == std::io::ErrorKind::AlreadyExists => {
                file = refused.file;
                number += 1;
            }
            Err(refused) => return Err(refused.error.into()),
        }
    }
}

/// What saves a result again once saved: its penalties by id with their
/// status, and its corrections by id with whether each is revoked.
type ChangesAfterSaving = (
    Vec<(usize, slotpilot_store::ResultPenaltyStatus)>,
    Vec<(usize, bool)>,
);

/// The [`ChangesAfterSaving`] of `result`.
fn changes_after_saving(result: &slotpilot_store::RaceResult) -> ChangesAfterSaving {
    (
        result
            .penalties
            .iter()
            .map(|penalty| (penalty.id, penalty.status))
            .collect(),
        result
            .corrections
            .iter()
            .map(|correction| (correction.id, correction.revoked))
            .collect(),
    )
}

/// What the cars should do: wait for the start lights while they count
/// down, else drive while the track power is on, else stop.
fn wanted_drive(snapshot: &Snapshot, counting_down: bool) -> Drive {
    if counting_down {
        Drive::Countdown
    } else if snapshot.track_power {
        Drive::Free
    } else {
        Drive::Halted
    }
}

/// The least role that may send `message`; `None`: anyone, also without
/// a login. Watching needs no login; every message changes something.
fn required_role(message: &ClientMessage) -> Option<Role> {
    let race_control = Some(Role::RaceControl);
    match message {
        ClientMessage::Chaos | ClientMessage::ProbeAck { .. } => None,
        ClientMessage::Start { .. }
        | ClientMessage::NameNextRun { .. }
        | ClientMessage::Pause
        | ClientMessage::Resume
        | ClientMessage::End
        | ClientMessage::Discard
        | ClientMessage::Restart
        | ClientMessage::SimPass { .. }
        | ClientMessage::SimLeave { .. }
        | ClientMessage::SimRefuelEnter { .. }
        | ClientMessage::SimRefuelExit { .. }
        | ClientMessage::SimSector { .. }
        | ClientMessage::SimChaos { .. }
        | ClientMessage::SelectTrack { .. }
        | ClientMessage::SelectRace { .. }
        | ClientMessage::ReloadProfiles
        | ClientMessage::AssignLane { .. }
        | ClientMessage::ChangeDriver { .. }
        | ClientMessage::Weather { .. }
        | ClientMessage::SelectKind { .. }
        | ClientMessage::SetMini { .. }
        | ClientMessage::EndRun
        | ClientMessage::DiscardHeat
        | ClientMessage::BackToSetup
        | ClientMessage::SetEntrants { .. }
        | ClientMessage::SetStartOrder { .. }
        | ClientMessage::DrawStartOrder
        | ClientMessage::RecoverRun
        | ClientMessage::DiscardRecovery
        | ClientMessage::GivePenalty { .. }
        | ClientMessage::RevokePenalty { .. }
        | ClientMessage::Correct { .. }
        | ClientMessage::RevokeCorrection { .. }
        | ClientMessage::ReplayStart { .. }
        | ClientMessage::ReplayControl { .. }
        | ClientMessage::ReplayStop => race_control,
    }
}

fn sim_error(error: SimError) -> ErrorCode {
    match error {
        SimError::UnknownLane => ErrorCode::UnknownLane,
        SimError::Disconnected => ErrorCode::NotAllowed,
    }
}

fn assign_error(error: RecordError) -> ErrorCode {
    match error {
        RecordError::Invalid(Invalid::Lane(_)) => ErrorCode::UnknownLane,
        RecordError::Invalid(Invalid::UnknownDriver(_)) => ErrorCode::UnknownDriver,
        RecordError::Invalid(Invalid::UnknownCar(_)) => ErrorCode::UnknownCar,
        RecordError::Invalid(Invalid::UnknownTeam(_)) => ErrorCode::UnknownTeam,
        RecordError::Invalid(Invalid::DriverTwice(_)) => ErrorCode::DriverTwice,
        error => {
            tracing::error!("cannot assign the lane: {error}");
            ErrorCode::NotAllowed
        }
    }
}

fn error_code(error: SessionError) -> ErrorCode {
    match error {
        SessionError::NotAllowed => ErrorCode::NotAllowed,
        SessionError::UnknownProfile => ErrorCode::UnknownProfile,
        SessionError::NoProfiles => ErrorCode::NoProfiles,
        SessionError::UnknownLane => ErrorCode::UnknownLane,
        SessionError::NoEntrants => ErrorCode::NoEntrants,
        SessionError::ChaosSwitchOn => ErrorCode::ChaosSwitchOn,
        SessionError::Invalid => ErrorCode::Invalid,
        SessionError::UnknownDriver => ErrorCode::UnknownDriver,
    }
}

/// Logs profile files that could not be used.
/// Logs what a browser asked for and whether it was done. Simulated
/// passes come back as track events, which are logged where they arrive.
fn log_message(message: &ClientMessage, role: Option<Role>, outcome: Result<(), ErrorCode>) {
    let simulated = matches!(
        message,
        ClientMessage::SimPass { .. }
            | ClientMessage::SimLeave { .. }
            | ClientMessage::SimRefuelEnter { .. }
            | ClientMessage::SimRefuelExit { .. }
            | ClientMessage::SimSector { .. }
            | ClientMessage::SimChaos { .. }
    );
    // Measured and logged where they arrive.
    if matches!(message, ClientMessage::ProbeAck { .. }) {
        return;
    }
    let by = role.map_or_else(|| "no login".to_owned(), |role| format!("{role:?}"));
    match outcome {
        Ok(()) if simulated => tracing::trace!("{message:?} ({by})"),
        Ok(()) => tracing::info!("{message:?} ({by})"),
        Err(code) if simulated => tracing::debug!("refused {message:?} ({by}): {code:?}"),
        Err(code) => tracing::info!("refused {message:?} ({by}): {code:?}"),
    }
}

pub fn report_problems(profiles: &Profiles) {
    for problem in &profiles.problems {
        tracing::warn!(
            "skipping profile {}: {}",
            problem.path.display(),
            problem.message
        );
    }
}

/// An error message for a browser, as JSON.
pub fn error_json(code: ErrorCode) -> String {
    to_json(&ServerMessage::Error { code })
}

/// The heartbeat, as JSON.
pub fn heartbeat_json() -> String {
    to_json(&ServerMessage::Heartbeat)
}

pub(crate) fn to_json(message: &ServerMessage) -> String {
    // Serializing these plain data types cannot fail.
    serde_json::to_string(message).expect("server message serializes")
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;

    use serde_json::{Value, json};
    use slotpilot_store::{
        CarInput, Database, DriverId, DriverInput, LaneAssignment, Melodies, Photos, SpeechOutput,
    };
    use tempfile::TempDir;

    use super::*;
    use crate::protocol::DeviceState;
    use slotpilot_store::ControllerKind;

    /// Race control: may do everything on the WebSocket.
    const STAFF: Option<Role> = Some(Role::RaceControl);

    /// An app on a fresh profile folder with the default profiles and an
    /// empty database.
    pub(crate) fn app() -> (App, std::sync::mpsc::Receiver<TrackEvent>, TempDir) {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, events) = app_on(&folder, db);
        (app, events, folder)
    }

    /// An app on `folder` and `db`, as the service starts on them, but with
    /// the start lights of the default race profiles it creates switched
    /// off, so that a start starts at once; race profiles the folder has
    /// already stay as they are.
    pub(crate) fn app_on(
        folder: &TempDir,
        db: Arc<Mutex<Database>>,
    ) -> (App, std::sync::mpsc::Receiver<TrackEvent>) {
        let profile_dir = ProfileDir::new(folder.path());
        let new_races = !folder.path().join("races").exists();
        profile_dir.create_defaults().unwrap();
        if new_races {
            for mut race in profile_dir.load().races {
                race.start_lights = None;
                profile_dir.update_race(&race).unwrap();
            }
        }
        let profiles = profile_dir.load();
        let (sim, connection) = Simulator::new(SIMULATOR_LANES);
        let devices = DeviceGroup::single(crate::devices::stand_in(), connection.controller);
        let session = Session::new(devices, profiles.tracks, profiles.races).unwrap();
        let roster = Roster::new(db, Photos::new(folder.path()), Melodies::new(folder.path()));
        (
            App::new(session, sim, profile_dir, roster),
            connection.events,
        )
    }

    /// The id of the chosen track's main device.
    fn main_id(app: &App) -> DeviceId {
        app.session().track().main_device().id
    }

    /// A controller that names its pins, as an OSRP device does.
    struct NamedPins;

    impl Controller for NamedPins {
        fn now(&self) -> slotpilot_core::Timestamp {
            slotpilot_core::Timestamp::from_millis(0)
        }

        fn info(&self) -> slotpilot_cc::ControllerInfo {
            slotpilot_cc::ControllerInfo {
                device_id: Some("F00D".into()),
                pins: vec![slotpilot_cc::PinName {
                    number: 4,
                    label: "DI1".into(),
                    input: true,
                    output: false,
                    pull_up: true,
                    pull_down: false,
                }],
                ..slotpilot_cc::ControllerInfo::default()
            }
        }
    }

    #[test]
    fn the_pins_of_a_device_are_known_after_it_connected() {
        let (app, _events, _folder) = app();
        assert_eq!(app.known_pins(Some("standard"), None), None);
        app.attach(&main_id(&app), Arc::new(NamedPins));
        let by_track = app.known_pins(Some("standard"), None).unwrap();
        assert_eq!(by_track.device_id, "F00D");
        assert_eq!(by_track.pins[0].label, "DI1");
        assert_eq!(app.known_pins(None, Some("F00D")), Some(by_track.clone()));
        assert_eq!(app.known_pins(None, Some("BEEF")), None);
        // So is the device of the track profile's device.
        let main = main_id(&app);
        assert_eq!(
            app.known_pins(Some("standard"), Some(main.as_str())),
            Some(by_track.clone())
        );
        // The simulator names none and changes nothing.
        app.attach(&main, Simulator::new(2).1.controller);
        assert!(app.known_pins(Some("standard"), None).is_some());
    }

    #[test]
    fn the_pins_of_a_legacy_controller_are_known_after_it_connected() {
        use slotpilot_cc_legacy::{due, usbbox};
        use slotpilot_cc_wiring::WiringConfig;
        let (app, _events, _folder) = app();
        // A USB box with 12 inputs and 4 outputs, box number 3.
        let (fake, state) = usbbox::fake::FakeBox::new();
        {
            let mut state = state.lock().unwrap();
            state.kind = 11;
            state.box_number = 3;
        }
        let timing = usbbox::Timing {
            idle_poll: std::time::Duration::from_millis(1),
            max_missed: 3,
        };
        let usb_box = usbbox::start(fake, WiringConfig::new(vec![]), timing).unwrap();
        app.attach(&main_id(&app), usb_box.controller.clone());
        let known = app.known_pins(Some("standard"), None).unwrap();
        assert_eq!(known.device_id, "legacy-usb-box:3");
        assert_eq!(known.pins.len(), 12);
        let outputs: Vec<u8> = known
            .pins
            .iter()
            .filter(|pin| pin.output)
            .map(|pin| pin.number)
            .collect();
        assert_eq!(outputs, [1, 2, 3, 4]);
        assert!(
            known
                .pins
                .iter()
                .all(|pin| pin.input && pin.label.is_empty())
        );
        assert_eq!(app.known_pins(None, Some("legacy-usb-box:3")), Some(known));
        // The Arduino Due with 47 inputs, by its port; the track now uses it.
        let (board, state) = due::fake::FakeBoard::new();
        state.lock().unwrap().board = [0x0E, 0x0E];
        let legacy = due::start_at(
            "/dev/ttyACM0",
            board,
            WiringConfig::new(vec![]),
            due::Timing::default(),
        )
        .unwrap();
        app.attach(&main_id(&app), legacy.controller.clone());
        let known = app.known_pins(Some("standard"), None).unwrap();
        assert_eq!(known.device_id, "legacy-due:/dev/ttyACM0");
        assert_eq!(known.pins.len(), 47);
        assert!(known.pins.iter().all(|pin| pin.input && !pin.output));
    }

    #[test]
    fn diagnostics_carry_the_names_of_the_pins() {
        let (app, _events, _folder) = app();
        app.attach(&main_id(&app), Arc::new(NamedPins));
        let info = app.diagnostics().devices[0].info.clone().unwrap();
        assert_eq!(info.device_id.as_deref(), Some("F00D"));
        assert_eq!(info.pins[0].label, "DI1");
    }

    fn add_driver(app: &App, name: &str) -> i64 {
        let input = DriverInput::named(name, &name[..3]);
        app.roster().db().create_driver(&input).unwrap().id.0
    }

    /// A track on the legacy controller: sensors on inputs 1 and 2, relays
    /// on outputs 3 and 4, a chaos button on input 5 for lane 2.
    const LEGACY_DUE_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Club track",
        "grid": "past_line",
        "devices": [{"id": "due", "name": "Due", "main": true,
                     "connection": {"kind": "legacy_arduino_due", "port": "/dev/ttyACM0"}}],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05,
             "sensor": {"device": "due", "input": 1, "active": "low"},
             "power": {"device": "due", "output": 3, "on": "high"}},
            {"color": "#ef4444", "min_lap_s": 0.05,
             "sensor": {"device": "due", "input": 2, "active": "low"},
             "power": {"device": "due", "output": 4, "on": "high"},
             "chaos_button": {"device": "due", "input": 5, "active": "low"}}
        ]
    }"##;

    fn choose_legacy_due_track(app: &App, folder: &TempDir) {
        fs::write(folder.path().join("tracks/club.json"), LEGACY_DUE_TRACK).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"club"}"#, STAFF)
            .unwrap();
    }

    #[test]
    fn a_track_on_the_legacy_due_needs_it_connected() {
        let (app, _events, folder) = app();
        assert_eq!(status(&app)["devices"][0]["kind"], "simulator");
        choose_legacy_due_track(&app, &folder);
        assert_eq!(
            status(&app)["devices"],
            json!([{
                "id": "due",
                "name": "Due",
                "kind": "legacy_arduino_due",
                "main": true,
                "on_failure": "pause",
                "state": "connecting",
                "error": null,
                "detail": null,
                "port": "/dev/ttyACM0",
                "box_number": null,
                "address": null,
                "uid": null,
                "clock": "main",
                "timing_inputs": true,
                "accuracy_ms": null,
                "found_config": null,
                "start_lights": []
            }])
        );
        assert_eq!(
            app.handle(r#"{"type":"start"}"#, STAFF),
            Err(ErrorCode::NotConnected)
        );
        assert_eq!(
            app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF),
            Err(ErrorCode::NotSimulated)
        );
        app.handle(r#"{"type":"select_track","id":"standard"}"#, STAFF)
            .unwrap();
        assert_eq!(status(&app)["devices"][0]["kind"], "simulator");
    }

    /// Waits until the status meets `condition`.
    fn wait_for_status(app: &App, condition: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let status = status(app);
            if condition(&status) {
                return status;
            }
            assert!(Instant::now() < deadline, "not in time: {status}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Waits until the snapshot meets `condition`.
    fn wait_for_snapshot(app: &App, condition: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let snapshot = snapshot(app);
            if condition(&snapshot) {
                return snapshot;
            }
            assert!(Instant::now() < deadline, "not in time: {snapshot}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn wait_for_legacy_due(
        board: &Arc<Mutex<slotpilot_cc_legacy::due::fake::FakeState>>,
        condition: impl Fn(&slotpilot_cc_legacy::due::fake::FakeState) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !condition(&board.lock().unwrap()) {
            assert!(
                Instant::now() < deadline,
                "the board did not get there: {:?}",
                board.lock().unwrap().outputs
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// A car passes on `lane`'s sensor (inputs 1 and 2) a while after the
    /// last event, and leaves it.
    fn fake_pass(board: &Arc<Mutex<slotpilot_cc_legacy::due::fake::FakeState>>, lane: u32) {
        use slotpilot_cc_legacy::due::fake::IDLE;
        let mut board = board.lock().unwrap();
        board.now += 200;
        board.event(IDLE & !(1 << lane));
        board.now += 20;
        board.event(IDLE);
    }

    #[test]
    fn a_race_runs_on_the_legacy_due_and_survives_a_lost_connection() {
        let (app, _events, folder) = app();
        let (opener, boards) = crate::connector::tests::fake_legacy_due_opener();
        let (sim, simulator) = Simulator::new(SIMULATOR_LANES);
        let thread_app = app.clone();
        let thread = std::thread::spawn(move || {
            crate::connector::run(
                &thread_app.link(),
                &thread_app,
                &sim,
                &simulator.into(),
                opener,
                Duration::from_millis(50),
            );
        });

        choose_legacy_due_track(&app, &folder);
        let board = boards.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_for_status(&app, |s| s["devices"][0]["state"] == "connected");
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        // Power on while the race runs.
        wait_for_legacy_due(&board, |b| b.outputs.last() == Some(&0b1100));
        fake_pass(&board, 0);
        wait_for_snapshot(&app, |s| s["standings"][0]["laps"] == 1);

        // Unplugged: the race pauses and race control sees why.
        let mut updates = app.subscribe();
        board.lock().unwrap().unplugged = true;
        wait_for_snapshot(&app, |s| s["state"] == "paused");
        let controller = &status(&app)["devices"][0];
        assert_eq!(controller["state"], "failed");
        assert_eq!(controller["error"], "lost");
        // The snapshot polled may be ahead of the messages sent out.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match updates.try_recv() {
                Ok(message) if message.contains(r#""kind":"connection_lost""#) => break,
                Ok(_) => {}
                Err(_) => {
                    assert!(
                        Instant::now() < deadline,
                        "the lost connection is announced"
                    );
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
        }

        // Plugged in again: a new board, whose clock began again. The power
        // stays off until race control resumes.
        let board = boards.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_for_status(&app, |s| s["devices"][0]["state"] == "connected");
        wait_for_legacy_due(&board, |b| b.outputs.last() == Some(&0));
        app.handle(r#"{"type":"resume"}"#, STAFF).unwrap();
        wait_for_legacy_due(&board, |b| b.outputs.last() == Some(&0b1100));
        fake_pass(&board, 0);
        let snapshot = wait_for_snapshot(&app, |s| s["standings"][0]["laps"] == 2);
        // The lap goes on from the race clock, not from the new board's.
        let lap = snapshot["standings"][0]["last_lap_ms"].as_u64().unwrap();
        assert!((200..5_000).contains(&lap), "lap of {lap} ms");

        app.link().stop();
        thread.join().unwrap();
    }

    /// A track on three legacy controllers: the main one with the
    /// sensors and lane 1's relay (output 3), "relays" (pausing the race
    /// when it fails) with lane 2's relay (output 4), and "lights" (only
    /// warning) with a start light's red lamps on outputs 1 to 5.
    const THREE_DUES_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Three devices",
        "grid": "past_line",
        "devices": [
            {"id": "due", "name": "Due", "main": true,
             "connection": {"kind": "legacy_arduino_due", "port": "/dev/ttyACM0"}},
            {"id": "relays", "name": "Relays",
             "connection": {"kind": "legacy_arduino_due", "port": "/dev/ttyACM1"}},
            {"id": "lights", "name": "Lights", "on_failure": "warn",
             "connection": {"kind": "legacy_arduino_due", "port": "/dev/ttyACM2"},
             "start_lights": [{"kind": "outputs",
                               "red": [{"output": 1, "on": "high"}, {"output": 2, "on": "high"},
                                       {"output": 3, "on": "high"}, {"output": 4, "on": "high"},
                                       {"output": 5, "on": "high"}]}]}
        ],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05,
             "sensor": {"device": "due", "input": 1, "active": "low"},
             "power": {"device": "due", "output": 3, "on": "high"}},
            {"color": "#ef4444", "min_lap_s": 0.05,
             "sensor": {"device": "due", "input": 2, "active": "low"},
             "power": {"device": "relays", "output": 4, "on": "high"}}
        ]
    }"##;

    type Board = Arc<Mutex<slotpilot_cc_legacy::due::fake::FakeState>>;

    /// `app` with a thread per device as the service has, each opening
    /// fake legacy controllers, whose ports and states come out of the
    /// channel.
    fn spawn_fake_dues(app: &App) -> std::sync::mpsc::Receiver<(String, Board)> {
        let (sender, boards) = std::sync::mpsc::channel();
        let thread_app = app.clone();
        app.links().spawn_with(move |_id, link| {
            let (app, link) = (thread_app.clone(), link.clone());
            let open = crate::connector::tests::fake_legacy_due_opener_to(sender.clone());
            std::thread::spawn(move || {
                let (sim, simulator) = Simulator::new(SIMULATOR_LANES);
                crate::connector::run(
                    &link,
                    &app,
                    &sim,
                    &simulator.into(),
                    open,
                    Duration::from_millis(50),
                );
            });
        });
        boards
    }

    /// The boards of `count` devices, by port.
    fn boards_by_port(
        boards: &std::sync::mpsc::Receiver<(String, Board)>,
        count: usize,
    ) -> std::collections::HashMap<String, Board> {
        (0..count)
            .map(|_| boards.recv_timeout(Duration::from_secs(5)).unwrap())
            .collect()
    }

    fn choose_three_dues_track(app: &App, folder: &TempDir) {
        fs::write(folder.path().join("tracks/three.json"), THREE_DUES_TRACK).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
            .unwrap();
    }

    fn all_connected(status: &Value) -> bool {
        status["devices"]
            .as_array()
            .unwrap()
            .iter()
            .all(|device| device["state"] == "connected")
    }

    #[test]
    fn every_device_of_the_track_is_connected_and_switched() {
        let (app, _events, folder) = app();
        let boards = spawn_fake_dues(&app);
        choose_three_dues_track(&app, &folder);
        let board = boards_by_port(&boards, 3);
        let status = wait_for_status(&app, all_connected);
        let ids: Vec<&str> = status["devices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|device| device["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["due", "relays", "lights"]);
        let diagnostics = app.diagnostics();
        assert!(
            diagnostics
                .devices
                .iter()
                .all(|device| device.clock_ms.is_some() && device.io.is_some())
        );

        // The start lights count down on the lights' device.
        let races = folder.path().join("races");
        fs::write(
            races.join("lights.json"),
            r#"{"format": "slotpilot.race", "version": 1, "name": "Lights",
                "mode": {"kind": "laps", "laps": 10}, "finish": "each_driver",
                "pause": {"running_lap": "continue", "race_clock": "runs"},
                "start_lights": {}}"#,
        )
        .unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_race","id":"lights"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        wait_for_legacy_due(&board["/dev/ttyACM2"], |b| {
            b.outputs.last().is_some_and(|mask| mask & 1 != 0)
        });
        app.handle(r#"{"type":"chaos"}"#, STAFF).unwrap();
        wait_for_legacy_due(&board["/dev/ttyACM2"], |b| b.outputs.last() == Some(&0));
        app.handle(r#"{"type":"select_race","id":"laps-10"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        // Each lane gets power from the device that has its relay.
        wait_for_legacy_due(&board["/dev/ttyACM0"], |b| b.outputs.last() == Some(&0b100));
        wait_for_legacy_due(&board["/dev/ttyACM1"], |b| {
            b.outputs.last() == Some(&0b1000)
        });
        fake_pass(&board["/dev/ttyACM0"], 0);
        wait_for_snapshot(&app, |s| s["standings"][0]["laps"] == 1);
        app.links().stop();
    }

    #[test]
    fn a_device_that_warns_does_not_pause_the_race_but_one_that_pauses_does() {
        let (app, _events, folder) = app();
        let boards = spawn_fake_dues(&app);
        choose_three_dues_track(&app, &folder);
        let board = boards_by_port(&boards, 3);
        wait_for_status(&app, all_connected);
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        wait_for_snapshot(&app, |s| s["state"] == "running");

        board["/dev/ttyACM2"].lock().unwrap().unplugged = true;
        wait_for_status(&app, |s| s["devices"][2]["state"] == "failed");
        assert_eq!(snapshot(&app)["state"], "running");

        board["/dev/ttyACM1"].lock().unwrap().unplugged = true;
        wait_for_snapshot(&app, |s| s["state"] == "paused");
        assert_eq!(status(&app)["devices"][1]["error"], "lost");
        app.links().stop();
    }

    #[test]
    fn a_connector_test_takes_only_the_device_it_tests() {
        use crate::connector_test::{ConnectorTest, TestSpec, TestTiming};
        let (app, _events, folder) = app();
        let boards = spawn_fake_dues(&app);
        choose_three_dues_track(&app, &folder);
        boards_by_port(&boards, 3);
        wait_for_status(&app, all_connected);
        let test = ConnectorTest::new(
            app.links().clone(),
            crate::connector_test::tests::fake_legacy_due_test_opener(),
            TestTiming::default(),
        );
        let states = |status: &Value| -> Vec<String> {
            status["devices"]
                .as_array()
                .unwrap()
                .iter()
                .map(|device| device["state"].as_str().unwrap().to_owned())
                .collect()
        };
        let spec = |port: &str| TestSpec::Hardware {
            device: crate::connector::Device::LegacyDue(port.into()),
        };

        // The relays' device pauses the race when it fails, so nothing
        // starts while it is tested.
        test.start(spec("/dev/ttyACM1"), false, None).unwrap();
        let status = wait_for_status(&app, |s| s["devices"][1]["state"] == "testing");
        assert_eq!(states(&status), ["connected", "testing", "connected"]);
        assert_eq!(
            app.handle(r#"{"type":"start"}"#, STAFF),
            Err(ErrorCode::NotConnected)
        );
        test.stop().unwrap();
        wait_for_status(&app, all_connected);

        // The lights' device only warns: the race may start without it.
        test.start(spec("/dev/ttyACM2"), false, None).unwrap();
        let status = wait_for_status(&app, |s| s["devices"][2]["state"] == "testing");
        assert_eq!(states(&status), ["connected", "connected", "testing"]);
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
        test.stop().unwrap();

        // A simulator of its own takes no device.
        test.start(
            TestSpec::Simulator {
                lanes: 2,
                options: slotpilot_cc_sim::SimOptions::default(),
            },
            false,
            None,
        )
        .unwrap();
        assert_eq!(
            states(&wait_for_status(&app, all_connected)),
            ["connected"; 3]
        );
        test.stop().unwrap();
        app.links().stop();
    }

    #[test]
    fn a_device_renamed_by_another_track_stays_connected() {
        let (app, _events, folder) = app();
        let boards = spawn_fake_dues(&app);
        choose_three_dues_track(&app, &folder);
        boards_by_port(&boards, 3);
        wait_for_status(&app, all_connected);
        // The same controllers, the relays as "power" and without the
        // lights.
        let renamed = THREE_DUES_TRACK
            .replace("\"Three devices\"", "\"Renamed\"")
            .replace("\"relays\"", "\"power\"")
            .replace(
                r#"{"id": "lights", "name": "Lights", "on_failure": "warn",
             "connection": {"kind": "legacy_arduino_due", "port": "/dev/ttyACM2"},
             "start_lights": [{"kind": "outputs",
                               "red": [{"output": 1, "on": "high"}, {"output": 2, "on": "high"},
                                       {"output": 3, "on": "high"}, {"output": 4, "on": "high"},
                                       {"output": 5, "on": "high"}]}]}"#,
                "",
            )
            .replace(
                r#""port": "/dev/ttyACM1"}},"#,
                r#""port": "/dev/ttyACM1"}}"#,
            );
        fs::write(folder.path().join("tracks/renamed.json"), renamed).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"renamed"}"#, STAFF)
            .unwrap();
        let status = wait_for_status(&app, |s| s["devices"].as_array().unwrap().len() == 2);
        assert_eq!(status["devices"][1]["id"], "power");
        assert!(all_connected(&status));
        // Neither is opened again.
        assert!(boards.recv_timeout(Duration::from_millis(300)).is_err());
        app.links().stop();
    }

    /// `track`, then the same devices with `from` named `to`, chosen and
    /// connected without any of them opened again.
    fn renamed_track(
        track: &str,
        (from, to): (&str, &str),
        before: impl FnOnce(&App, &std::collections::HashMap<String, Board>),
    ) -> (App, TempDir, std::collections::HashMap<String, Board>) {
        let (app, _events, folder) = app();
        let boards = spawn_fake_dues(&app);
        let renamed = track
            .replace("\"Three devices\"", "\"Renamed\"")
            .replace(&format!("\"{from}\""), &format!("\"{to}\""));
        fs::write(folder.path().join("tracks/three.json"), track).unwrap();
        fs::write(folder.path().join("tracks/renamed.json"), renamed).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
            .unwrap();
        let board = boards_by_port(&boards, 3);
        wait_for_status(&app, all_connected);
        before(&app, &board);
        app.handle(r#"{"type":"select_track","id":"renamed"}"#, STAFF)
            .unwrap();
        assert!(boards.recv_timeout(Duration::from_millis(100)).is_err());
        (app, folder, board)
    }

    #[test]
    fn a_renamed_device_that_warns_still_does_not_pause_the_race() {
        let (app, _folder, board) = renamed_track(THREE_DUES_TRACK, ("lights", "lamps"), |_, _| {});
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        board["/dev/ttyACM2"].lock().unwrap().unplugged = true;
        wait_for_status(&app, |s| s["devices"][2]["state"] == "failed");
        // Time for the loss to reach the race.
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(snapshot(&app)["state"], "running");
        app.links().stop();
    }

    #[test]
    fn passes_of_a_renamed_device_stay_on_the_main_devices_clock() {
        // Lane 2's sensor is on the relays' device, whose clock is far
        // ahead of the main device's from the start: one that jumped while
        // connected could leave the matching a sample from before.
        let track = THREE_DUES_TRACK
            .replace(
                r#""sensor": {"device": "due", "input": 2"#,
                r#""sensor": {"device": "relays", "input": 2"#,
            )
            .replace("/dev/ttyACM1", "/dev/ttyACM1-ahead");
        assert_ne!(track, THREE_DUES_TRACK);
        let (app, _folder, board) = renamed_track(&track, ("relays", "power"), |_, _| {});
        let deadline = Instant::now() + Duration::from_secs(20);
        while app.handle(r#"{"type":"start"}"#, STAFF).is_err() {
            assert!(Instant::now() < deadline, "not ready: {}", status(&app));
            app.sync_clocks();
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(200));
        fake_pass(&board["/dev/ttyACM1-ahead"], 1);
        let snapshot = wait_for_snapshot(&app, |s| s["standings"][0]["laps"] == 1);
        assert_eq!(snapshot["standings"][0]["lane"], 1);
        let lap = snapshot["standings"][0]["last_lap_ms"].as_u64().unwrap();
        assert!(lap < 10_000, "lap of {lap} ms");
        app.links().stop();
    }

    #[test]
    fn switching_the_last_chaos_switch_off_resumes_only_when_race_control_could() {
        use slotpilot_cc_legacy::due::fake::IDLE;
        let (app, _events, folder) = app();
        let boards = spawn_fake_dues(&app);
        // A switch on the relays' device; the main device stays lost.
        let track = THREE_DUES_TRACK
            .replacen(
                r#""lanes": ["#,
                r#""chaos_buttons": [{"device": "relays", "input": 7, "active": "low",
                                      "kind": "switch"}],
        "lanes": ["#,
                1,
            )
            .replace("/dev/ttyACM0", "/dev/ttyACM0-once");
        fs::write(folder.path().join("tracks/three.json"), track).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
            .unwrap();
        let board = boards_by_port(&boards, 3);
        wait_for_status(&app, all_connected);
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        wait_for_snapshot(&app, |s| s["state"] == "running");
        let switch = |on: bool| {
            let inputs = if on { IDLE & !(1 << 6) } else { IDLE };
            board["/dev/ttyACM1"].lock().unwrap().event(inputs);
        };
        switch(true);
        wait_for_snapshot(&app, |s| s["state"] == "paused");
        switch(false);
        wait_for_snapshot(&app, |s| s["state"] == "running");

        // The main device is lost during the switch's pause.
        switch(true);
        wait_for_snapshot(&app, |s| s["state"] == "paused");
        board["/dev/ttyACM0-once"].lock().unwrap().unplugged = true;
        wait_for_status(&app, |s| s["devices"][0]["state"] == "failed");
        switch(false);
        wait_for_snapshot(&app, |s| s["chaos_switches"] == json!([]));
        // Time for a resume to reach the race.
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(snapshot(&app)["state"], "paused");
        assert_eq!(
            app.handle(r#"{"type":"resume"}"#, STAFF),
            Err(ErrorCode::NotConnected)
        );
        app.links().stop();
    }

    #[test]
    fn switching_the_last_chaos_switch_off_resumes_no_race_during_a_firmware_update() {
        let (app, events, folder) = app();
        fs::write(folder.path().join("tracks/switch.json"), SWITCH_TRACK).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"switch"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"sim_chaos","lane":0}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        assert_eq!(snapshot(&app)["state"], "paused");
        app.firmware_updating().store(true, Ordering::SeqCst);
        app.handle(r#"{"type":"sim_chaos","lane":0}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        let shown = snapshot(&app);
        assert_eq!(shown["chaos_switches"], json!([]));
        assert_eq!(shown["state"], "paused");
        app.firmware_updating().store(false, Ordering::SeqCst);
        app.handle(r#"{"type":"resume"}"#, STAFF).unwrap();
    }

    #[test]
    fn a_chaos_switch_on_while_its_device_is_renamed_can_be_switched_off() {
        use slotpilot_cc_legacy::due::fake::IDLE;
        let track = THREE_DUES_TRACK.replacen(
            r#""lanes": ["#,
            r#""chaos_buttons": [{"device": "relays", "input": 7, "active": "low",
                                  "kind": "switch"}],
        "lanes": ["#,
            1,
        );
        assert_ne!(track, THREE_DUES_TRACK);
        let (app, _folder, board) = renamed_track(&track, ("relays", "power"), |app, board| {
            board["/dev/ttyACM1"]
                .lock()
                .unwrap()
                .event(IDLE & !(1 << 6));
            wait_for_snapshot(app, |s| s["chaos_switches"] == json!([null]));
        });
        assert_eq!(snapshot(&app)["chaos_switches"], json!([null]));
        board["/dev/ttyACM1"].lock().unwrap().event(IDLE);
        wait_for_snapshot(&app, |s| s["chaos_switches"] == json!([]));
        app.links().stop();
    }

    #[test]
    fn start_waits_for_the_main_and_pausing_devices_but_not_for_one_that_warns() {
        let (app, _events, folder) = app();
        let boards = spawn_fake_dues(&app);
        // Nothing answers where the relays should be.
        let track = THREE_DUES_TRACK.replace("/dev/ttyACM1", "missing");
        fs::write(folder.path().join("tracks/three.json"), track).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
            .unwrap();
        boards_by_port(&boards, 2);
        wait_for_status(&app, |s| {
            s["devices"][0]["state"] == "connected"
                && s["devices"][1]["state"] == "failed"
                && s["devices"][2]["state"] == "connected"
        });
        assert_eq!(
            app.handle(r#"{"type":"start"}"#, STAFF),
            Err(ErrorCode::NotConnected)
        );
        // Relays are switched for a test only where their device is there.
        assert_eq!(app.set_lane_power(0, false), Ok(()));
        assert_eq!(
            app.set_lane_power(1, false),
            Err(PowerTestError::NotConnected)
        );

        // Nothing answers where the lights should be: a run starts all the
        // same.
        let track = THREE_DUES_TRACK.replace("/dev/ttyACM2", "missing");
        fs::write(folder.path().join("tracks/three.json"), track).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        boards_by_port(&boards, 1);
        wait_for_status(&app, |s| {
            s["devices"][1]["state"] == "connected" && s["devices"][2]["state"] == "failed"
        });
        assert_eq!(app.handle(r#"{"type":"start"}"#, STAFF), Ok(()));
        app.links().stop();
    }

    #[test]
    fn start_waits_for_a_device_refused_for_its_wiring() {
        let (app, _events, folder) = app();
        // The lights' board has too few outputs for its lamps.
        let track = THREE_DUES_TRACK.replacen("/dev/ttyACM2", "/dev/small", 1);
        fs::write(folder.path().join("tracks/three.json"), track).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
            .unwrap();
        let boards = spawn_fake_dues(&app);
        boards_by_port(&boards, 3);
        let status = wait_for_status(&app, |s| {
            s["devices"][0]["state"] == "connected"
                && s["devices"][1]["state"] == "connected"
                && s["devices"][2]["state"] == "failed"
        });
        assert_eq!(status["devices"][2]["error"], "wiring");
        assert_eq!(
            app.handle(r#"{"type":"start"}"#, STAFF),
            Err(ErrorCode::NotConnected)
        );
        app.links().stop();
    }

    #[test]
    fn start_waits_until_devices_with_timing_inputs_are_synced() {
        let (app, _events, folder) = app();
        // Lane 2's sensor is on the relays' board.
        let track = THREE_DUES_TRACK.replacen(
            r#""sensor": {"device": "due", "input": 2"#,
            r#""sensor": {"device": "relays", "input": 2"#,
            1,
        );
        fs::write(folder.path().join("tracks/three.json"), track).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"three"}"#, STAFF)
            .unwrap();
        let boards = spawn_fake_dues(&app);
        boards_by_port(&boards, 3);
        let connected = wait_for_status(&app, all_connected);
        assert_eq!(connected["devices"][1]["timing_inputs"], true);
        assert_eq!(connected["devices"][1]["clock"], "syncing");
        assert_eq!(
            app.handle(r#"{"type":"start"}"#, STAFF),
            Err(ErrorCode::NotConnected)
        );
        // The lights' device has no timing inputs, so its clock does not
        // hold the start.
        assert_eq!(connected["devices"][2]["timing_inputs"], false);
        let deadline = Instant::now() + Duration::from_secs(10);
        while status(&app)["devices"][1]["clock"] != "synced" {
            assert!(Instant::now() < deadline, "not synced: {}", status(&app));
            app.sync_clocks();
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(status(&app)["devices"][1]["accuracy_ms"].as_u64().is_some());
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.links().stop();
    }

    #[test]
    fn race_events_follow_the_snapshot_to_every_browser() {
        let (app, _events, _folder) = app();
        let mut updates = app.subscribe();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        let first: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(first["type"], "snapshot");
        let second: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(
            second,
            json!({"type": "announcements", "events": [{"kind": "race_started"}]})
        );
        // Nothing new happened: only the snapshot.
        app.tick();
        let third: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(third["type"], "snapshot");
        assert!(updates.try_recv().is_err());
    }

    #[test]
    fn passes_send_no_probe_until_an_administrator_switches_measuring_on() {
        let (app, _events, _folder) = app();
        assert!(!app.diagnostics().latency_on);
        let mut updates = app.subscribe();
        let at = app.session().devices().now();
        app.main_event(TrackEvent::Pass { lane: 1, at });
        let first: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(first["type"], "snapshot");
        assert!(updates.try_recv().is_err());

        // Switched off again, answers to the probes sent meanwhile no
        // longer count.
        app.set_latency(true);
        assert!(app.diagnostics().latency_on);
        app.main_event(TrackEvent::Pass { lane: 1, at });
        let _snapshot = updates.try_recv().unwrap();
        let probe: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        app.set_latency(false);
        let ack = json!({"type": "probe_ack", "id": probe["id"], "display": "tv"}).to_string();
        app.handle(&ack, None).unwrap();
        assert!(app.diagnostics().latency.is_empty());
        assert!(!app.diagnostics().latency_on);
    }

    #[test]
    fn a_pass_is_followed_by_a_probe_that_browsers_answer() {
        let (app, _events, _folder) = app();
        app.set_latency(true);
        let mut updates = app.subscribe();
        let at = app.session().devices().now();
        app.main_event(TrackEvent::Pass { lane: 1, at });
        let first: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(first["type"], "snapshot");
        let probe: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(probe["type"], "probe");
        let id = probe["id"].as_u64().unwrap();
        // Other changes send no probe.
        app.tick();
        let _snapshot = updates.try_recv().unwrap();
        assert!(updates.try_recv().is_err());

        // Any browser answers, also without a login.
        let ack = json!({"type": "probe_ack", "id": id, "display": "tv"}).to_string();
        app.handle(&ack, None).unwrap();
        let latency = app.diagnostics().latency;
        assert_eq!(latency.len(), 1);
        assert_eq!(latency[0].display, "tv");
        assert_eq!(latency[0].count, 1);
        assert_eq!(latency[0].last.lane, 1);
        // An unknown probe changes nothing and is no error.
        let unknown = json!({"type": "probe_ack", "id": id + 7, "display": "tv"}).to_string();
        app.handle(&unknown, None).unwrap();
        assert_eq!(app.diagnostics().latency[0].count, 1);

        app.clear_latency();
        assert!(app.diagnostics().latency.is_empty());
    }

    /// The messages sent so far that are replays, as JSON.
    fn replays(updates: &mut broadcast::Receiver<String>) -> Vec<Value> {
        std::iter::from_fn(|| updates.try_recv().ok())
            .map(|text| serde_json::from_str::<Value>(&text).unwrap())
            .filter(|message| message["type"] == "replay")
            .collect()
    }

    #[test]
    fn race_control_replays_a_saved_run_on_every_display_until_a_run_starts() {
        let (app, _events, _folder) = app();
        app.handle(r#"{"type":"start","name":"Club race"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF)
            .unwrap();
        // A replay waits until no run is under way.
        let id = {
            app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
            app.roster().db().results().unwrap()[0].id.0
        };
        let start = json!({"type": "replay_start", "result": id}).to_string();
        assert_eq!(app.handle(&start, None), Err(ErrorCode::Unauthorized));
        assert_eq!(
            app.handle(r#"{"type":"replay_start","result":999}"#, STAFF),
            Err(ErrorCode::UnknownResult)
        );
        assert_eq!(
            app.handle(r#"{"type":"replay_control","speed":2}"#, STAFF),
            Err(ErrorCode::NotAllowed)
        );
        let mut updates = app.subscribe();
        app.handle(&start, STAFF).unwrap();
        let sent = replays(&mut updates);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["replay"]["result"], id);
        assert_eq!(sent[0]["replay"]["scope"], "all");
        assert_eq!(sent[0]["replay"]["name"], "Club race");
        assert_eq!(sent[0]["replay"]["snapshot"]["kind"], "race");
        // A display connecting now gets it too.
        assert_eq!(app.feed().pending.len(), 3);
        app.handle(r#"{"type":"replay_control","speed":3}"#, STAFF)
            .expect_err("1, 2, 4 or 8");
        app.handle(
            r#"{"type":"replay_control","speed":8,"paused":true}"#,
            STAFF,
        )
        .unwrap();
        let sent = replays(&mut updates);
        assert_eq!(sent[0]["replay"]["speed"], 8);
        assert_eq!(sent[0]["replay"]["paused"], true);
        // Back to setup keeps it; the start ends it at once.
        app.handle(r#"{"type":"back_to_setup"}"#, STAFF).unwrap();
        assert!(app.replay.lock_or_recover().is_some());
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        let sent = replays(&mut updates);
        assert_eq!(sent.last().unwrap()["replay"], Value::Null);
        assert!(app.replay.lock_or_recover().is_none());
        // Not while a run is under way.
        assert_eq!(app.handle(&start, STAFF), Err(ErrorCode::NotAllowed));
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        app.handle(&start, STAFF).unwrap();
        app.handle(r#"{"type":"replay_stop"}"#, STAFF).unwrap();
        assert_eq!(replays(&mut updates).last().unwrap()["replay"], Value::Null);
    }

    #[test]
    fn a_start_names_its_run() {
        let (app, _events, _folder) = app();
        let db = || app.roster().db();
        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
            .unwrap();
        let long = format!(r#"{{"type":"start","name":"{}"}}"#, "x".repeat(61));
        assert_eq!(app.handle(&long, STAFF), Err(ErrorCode::Invalid));
        assert!(app.in_setup());
        app.handle(r#"{"type":"start","name":"  Club practice "}"#, STAFF)
            .unwrap();
        let run = app.run_id().unwrap();
        assert_eq!(
            db().run_name(&run).unwrap().as_deref(),
            Some("Club practice")
        );
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        let results = db().results().unwrap();
        assert_eq!(results[0].name.as_deref(), Some("Club practice"));
        // Discarded, the run takes its name along.
        app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
        assert_eq!(db().run_name(&run).unwrap(), None);
        // A start without a name names nothing once the name of the next
        // run is taken away.
        app.handle(r#"{"type":"name_next_run","name":""}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start","name":"  "}"#, STAFF)
            .unwrap();
        let next = app.run_id().unwrap();
        assert_ne!(next, run);
        assert_eq!(db().run_name(&next).unwrap(), None);
    }

    #[test]
    fn the_name_of_the_next_run_is_shared_with_every_display() {
        let (app, _events, _folder) = app();
        let db = || app.roster().db();
        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
            .unwrap();
        let name = r#"{"type":"name_next_run","name":"  Club practice "}"#;
        assert_eq!(app.handle(name, None), Err(ErrorCode::Unauthorized));
        let long = format!(r#"{{"type":"name_next_run","name":"{}"}}"#, "x".repeat(61));
        assert_eq!(app.handle(&long, STAFF), Err(ErrorCode::Invalid));
        assert_eq!(snapshot(&app).get("next_run_name"), None);
        let mut updates = app.subscribe();
        app.handle(name, STAFF).unwrap();
        let sent: Vec<Value> = std::iter::from_fn(|| updates.try_recv().ok())
            .map(|text| serde_json::from_str::<Value>(&text).unwrap())
            .filter(|message| message["type"] == "snapshot")
            .collect();
        assert_eq!(sent.last().unwrap()["next_run_name"], "Club practice");

        // A start without a name of its own, as the buttons over a race
        // view give it, names the run with it.
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        let run = app.run_id().unwrap();
        assert_eq!(
            db().run_name(&run).unwrap().as_deref(),
            Some("Club practice")
        );
        assert_eq!(snapshot(&app)["next_run_name"], "Club practice");
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"back_to_setup"}"#, STAFF).unwrap();
        assert_eq!(snapshot(&app).get("next_run_name"), None);

        // A start's own name wins and becomes the name of the next run.
        app.handle(r#"{"type":"name_next_run","name":"Warm-up"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start","name":"Final"}"#, STAFF)
            .unwrap();
        let run = app.run_id().unwrap();
        assert_eq!(db().run_name(&run).unwrap().as_deref(), Some("Final"));
        assert_eq!(snapshot(&app)["next_run_name"], "Final");
        // One refused keeps the name as it was.
        assert_eq!(
            app.handle(r#"{"type":"start","name":"Other"}"#, STAFF),
            Err(ErrorCode::NotAllowed)
        );
        assert_eq!(snapshot(&app)["next_run_name"], "Final");
        // Taken away with nothing in it, also while a run is under way.
        app.handle(r#"{"type":"name_next_run"}"#, STAFF).unwrap();
        assert_eq!(snapshot(&app).get("next_run_name"), None);
        assert_eq!(db().run_name(&run).unwrap().as_deref(), Some("Final"));
    }

    #[test]
    fn the_name_of_the_next_run_survives_a_restart_of_the_service() {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = app_on(&folder, db.clone());
        app.handle(r#"{"type":"name_next_run","name":"Club race"}"#, STAFF)
            .unwrap();
        drop(app);
        let (app, _events) = app_on(&folder, db.clone());
        assert_eq!(snapshot(&app)["next_run_name"], "Club race");
        app.handle(r#"{"type":"name_next_run","name":""}"#, STAFF)
            .unwrap();
        drop(app);
        let (app, _events) = app_on(&folder, db);
        assert_eq!(snapshot(&app).get("next_run_name"), None);
    }

    #[test]
    fn finished_runs_are_saved_and_discarded_ones_deleted() {
        let (app, _events, _folder) = app();
        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        let results = app.roster().db().results().unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(
            results[0].result.kind,
            slotpilot_store::ResultKind::Practice
        );
        // Discarding the ended practice throws its result away.
        app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
        assert!(app.roster().db().results().unwrap().is_empty());
    }

    #[test]
    fn the_session_learns_the_track_record_from_the_saved_results() {
        let (app, _events, _folder) = app();
        app.publish();
        assert_eq!(app.session().wants_track_record(), None);
        assert_eq!(app.session().track_record_ms(), None);
        // A practice on the chosen track, saved as it ends, with laps.
        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        let mut saved = app.roster().db().results().unwrap().remove(0);
        saved.result.entries.push(slotpilot_store::ResultEntry {
            reaction_s: None,
            start_gap_s: None,
            levels: None,
            shared_place: None,
            knocked_out: None,
            tires: None,
            position: 1,
            lane: Some(1),
            driver: None,
            car: None,
            laps: 2,
            time_s: None,
            best_lap_s: Some(3.456),
            penalty_s: 0.0,
            finished: false,
            heats: None,
            lap_times_s: vec![4.0, 3.456],
            timed_laps: Vec::new(),
            laps_deducted: 0,
            disqualified: false,
            lap_timing: Vec::new(),
            scale: None,
            pit_stops: Vec::new(),
            team: None,
            drivers: Vec::new(),
            driver_changes: Vec::new(),
            lap_drivers: Vec::new(),
        });
        app.roster()
            .db()
            .update_result(saved.id, &saved.result)
            .unwrap();
        // The session asks again after a result was saved or another track
        // was chosen.
        app.session().set_track_record("elsewhere", None);
        app.publish();
        assert_eq!(app.session().track_record_ms(), Some(3_456));
    }

    #[test]
    fn a_race_saved_goes_to_the_series_chosen_and_shows_its_table() {
        use slotpilot_store::{PointsScheme, RoundInput, SeriesId, SeriesInput};
        let (app, events, _folder) = app();
        let anna = add_driver(&app, "Anna");
        let (series, round) = {
            let db = app.roster().db();
            let series = db
                .create_series(&SeriesInput {
                    name: "Cup".to_owned(),
                    scheme: PointsScheme::f1(),
                    ..SeriesInput::default()
                })
                .unwrap();
            let round = db
                .add_round(SeriesId(series.id), &RoundInput::default())
                .unwrap();
            (series.id, round.0)
        };
        app.set_series_choice(Some(SeriesChoice {
            series,
            round: Some(round),
        }));
        assert_eq!(
            snapshot(&app)["series_choice"],
            json!({"series": series, "round": round})
        );
        let assign = json!({"type": "assign_lane", "lane": 0, "driver": anna, "car": null});
        app.handle(&assign.to_string(), STAFF).unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        for lane in [0, 0] {
            let pass = json!({"type": "sim_pass", "lane": lane});
            app.handle(&pass.to_string(), STAFF).unwrap();
            app.main_event(events.try_recv().unwrap());
        }
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        let last = snapshot(&app);
        assert_eq!(last["state"], "over");
        let table = &last["podium"]["series"];
        assert_eq!(table["name"], "Cup");
        assert_eq!(table["kind"], "drivers");
        assert_eq!(table["round_number"], 1);
        assert_eq!(table["rows"][0]["name"], "Anna");
        assert_eq!(table["rows"][0]["points"], 25);
        assert_eq!(table["rows"][0]["gained"], 25);
        // The round chosen has its race: the next result goes to the next.
        assert_eq!(
            last["series_choice"],
            json!({"series": series, "round": null})
        );
        assert_eq!(app.series_choice().unwrap().round, None);
        let rounds = app
            .roster()
            .db()
            .series(SeriesId(series))
            .unwrap()
            .unwrap()
            .rounds;
        assert!(rounds[0].race.is_some());
    }

    #[test]
    fn the_messages_match_the_specification() {
        let (app, events, _folder) = app();
        let mut updates = app.subscribe();
        let anna = add_driver(&app, "Anna");
        let assign = json!({"type": "assign_lane", "lane": 0, "driver": anna, "car": null});
        app.handle(&assign.to_string(), STAFF).unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        for lane in [0, 1, 0, 1] {
            let pass = json!({"type": "sim_pass", "lane": lane});
            app.handle(&pass.to_string(), STAFF).unwrap();
            app.main_event(events.try_recv().unwrap());
        }
        let penalty = json!({"type": "give_penalty", "lane": 0, "name": "Pushing",
                             "penalty": {"kind": "time", "time_ms": 5000}});
        app.handle(&penalty.to_string(), STAFF).unwrap();
        let correction = json!({"type": "correct", "lane": 1,
                                "correction": {"kind": "adjust_laps", "laps": 1}});
        app.handle(&correction.to_string(), STAFF).unwrap();
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();

        let mut messages: Vec<Value> = std::iter::from_fn(|| updates.try_recv().ok())
            .map(|text| serde_json::from_str(&text).unwrap())
            .collect();
        messages.push(snapshot(&app));
        messages.push(status(&app));
        messages.push(serde_json::from_str(&error_json(ErrorCode::NotAllowed)).unwrap());
        let last = messages
            .iter()
            .rev()
            .find(|m| m["type"] == "snapshot")
            .unwrap();
        assert_eq!(last["state"], "over");
        assert!(last["podium"].is_object(), "{last}");
        assert!(messages.iter().any(|m| m["type"] == "announcements"));
        let schema = json!({"$ref": "#/components/schemas/ServerMessage"});
        for message in &messages {
            crate::openapi::assert_matches(schema.clone(), message);
        }
    }

    #[test]
    fn changes_from_many_threads_reach_the_journal_and_the_browsers_in_order() {
        let (app, _events, _folder) = app();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        let mut updates = app.subscribe();
        let watcher = std::thread::spawn(move || {
            // The penalties each snapshot shows: never fewer than before.
            let mut shown = Vec::new();
            loop {
                match updates.blocking_recv() {
                    Ok(text) => {
                        let message: Value = serde_json::from_str(&text).unwrap();
                        if message["type"] == "snapshot" {
                            shown.push(message["penalties"].as_array().unwrap().len());
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => return shown,
                }
            }
        });
        let threads: Vec<_> = (0..6)
            .map(|thread| {
                let app = app.clone();
                std::thread::spawn(move || {
                    for n in 0..20 {
                        let penalty = json!({"type": "give_penalty", "lane": thread % 2,
                            "name": format!("{thread}-{n}"),
                            "penalty": {"kind": "time", "time_ms": 1000}});
                        app.handle(&penalty.to_string(), STAFF).unwrap();
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        // In the order the session gave them.
        let given: Vec<String> = snapshot(&app)["penalties"]
            .as_array()
            .unwrap()
            .iter()
            .map(|penalty| penalty["name"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(given.len(), 120);
        let journaled: Vec<String> = app
            .roster()
            .db()
            .journal()
            .unwrap()
            .iter()
            .map(|entry| serde_json::from_str::<Value>(entry).unwrap())
            .filter(|entry| entry["type"] == "penalty")
            .map(|entry| entry["name"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(journaled, given);
        drop(app);
        let shown = watcher.join().unwrap();
        assert!(
            shown.is_sorted(),
            "a snapshot showed fewer penalties than one before it: {shown:?}"
        );
        assert_eq!(shown.last(), Some(&120));
    }

    #[test]
    fn a_race_survives_a_restart_of_the_service() {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, events) = app_on(&folder, db.clone());
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"sim_pass","lane":1}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        app.tick();
        assert!(db.lock().unwrap().journal().unwrap().len() >= 4);
        assert!(db.lock().unwrap().journal_clock().unwrap().is_some());
        drop(app);

        let (app, _events) = app_on(&folder, db.clone());
        let offer = &status(&app)["recovery"];
        assert_eq!(offer["kind"], "race");
        assert_eq!(
            app.handle(r#"{"type":"recover_run"}"#, None),
            Err(ErrorCode::Unauthorized)
        );
        app.handle(r#"{"type":"recover_run"}"#, STAFF).unwrap();
        assert_eq!(snapshot(&app)["state"], "paused");
        assert_eq!(status(&app)["recovery"], Value::Null);
        app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
        assert!(db.lock().unwrap().journal().unwrap().is_empty());

        // Nothing to continue: no question.
        let (app, _events) = app_on(&folder, db);
        assert_eq!(status(&app)["recovery"], Value::Null);
    }

    #[test]
    fn a_result_lost_after_the_journal_was_written_is_saved_on_the_next_start() {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, events) = app_on(&folder, db.clone());
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"sim_pass","lane":1}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        let saved = db.lock().unwrap().results().unwrap();
        assert_eq!(saved.len(), 1);
        drop(app);

        // Saved before the service stopped: kept as it is.
        let (app, _events) = app_on(&folder, db.clone());
        assert_eq!(status(&app)["recovery"], Value::Null);
        let results = db.lock().unwrap().results().unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, saved[0].id);
        drop(app);

        // As if the service had stopped between the journal and the result.
        let (app, events) = app_on(&folder, db.clone());
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        let run = app.run_id().unwrap();
        let lost = db
            .lock()
            .unwrap()
            .run_results(&run)
            .unwrap()
            .remove(0)
            .result;
        db.lock().unwrap().delete_run(&run).unwrap();
        drop(app);

        let (app, _events) = app_on(&folder, db.clone());
        assert_eq!(status(&app)["recovery"], Value::Null);
        let results = db.lock().unwrap().run_results(&run).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].result.entries, lost.entries);
        assert!(db.lock().unwrap().journal().unwrap().is_empty());
        assert_eq!(db.lock().unwrap().results().unwrap().len(), 2);
        drop(app);
    }

    #[test]
    fn a_penalty_lost_after_the_journal_was_written_is_saved_on_the_next_start() {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, events) = app_on(&folder, db.clone());
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"end"}"#, STAFF).unwrap();
        let run = app.run_id().unwrap();
        let unpenalized = db.lock().unwrap().run_results(&run).unwrap().remove(0);
        // A penalty after the end saves the result again.
        let penalty = json!({"type": "give_penalty", "lane": 0, "name": "Pushing",
                             "penalty": {"kind": "time", "time_ms": 5000}});
        app.handle(&penalty.to_string(), STAFF).unwrap();
        let penalized = db.lock().unwrap().run_results(&run).unwrap().remove(0);
        assert_eq!(penalized.result.penalties.len(), 1);
        // As if the service had stopped between the journal and the result.
        db.lock()
            .unwrap()
            .update_result(unpenalized.id, &unpenalized.result)
            .unwrap();
        drop(app);

        let (app, _events) = app_on(&folder, db.clone());
        let results = db.lock().unwrap().run_results(&run).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, unpenalized.id);
        let penalty = |result: &slotpilot_store::RaceResult| {
            let penalty = &result.penalties[0];
            (penalty.id, penalty.penalty, penalty.name.clone())
        };
        assert_eq!(results[0].result.penalties.len(), 1);
        assert_eq!(penalty(&results[0].result), penalty(&penalized.result));
        drop(app);
    }

    /// An app whose database is a file in `folder`, as in the service.
    pub(crate) fn app_with_db_file(folder: &TempDir) -> (App, Arc<Mutex<Database>>) {
        let path = folder.path().join(db::FILE_NAME);
        let db = Arc::new(Mutex::new(Database::open(&path).unwrap()));
        let (app, _events) = app_on(folder, db.clone());
        (app, db)
    }

    fn driver_names(db: &Mutex<Database>) -> Vec<String> {
        let drivers = db.lock().unwrap().drivers().unwrap();
        drivers
            .into_iter()
            .map(|driver| driver.name.full())
            .collect()
    }

    pub(crate) fn stage(folder: &TempDir, zip: Vec<u8>) -> StagedRestore {
        slotpilot_store::stage_restore(
            folder.path(),
            std::io::Cursor::new(zip),
            &slotpilot_store::Limits::default(),
        )
        .unwrap()
    }

    pub(crate) fn backup(app: &App) -> Vec<u8> {
        app.write_backup(std::io::Cursor::new(Vec::new()), SystemTime::now())
            .unwrap()
            .into_inner()
    }

    #[test]
    fn the_status_tells_of_changed_presets_and_of_a_restore() {
        let folder = tempfile::tempdir().unwrap();
        let (app, _db) = app_with_db_file(&folder);
        let first = app.presets_revision();
        assert_eq!(status(&app)["presets_revision"], json!(first));
        app.presets_changed();
        let changed = app.presets_revision();
        assert_ne!(changed, first);
        assert_eq!(status(&app)["presets_revision"], json!(changed));
        let saved = backup(&app);
        app.restore(stage(&folder, saved), SystemTime::now())
            .unwrap();
        assert_ne!(app.presets_revision(), changed);
        assert_eq!(
            status(&app)["presets_revision"],
            json!(app.presets_revision())
        );
    }

    #[test]
    fn a_backup_is_restored_in_setup_and_the_service_goes_on_with_it() {
        let folder = tempfile::tempdir().unwrap();
        let (app, db) = app_with_db_file(&folder);
        let anna = add_driver(&app, "Anna");
        let message = json!({"type": "assign_lane", "lane": 0, "driver": anna, "car": null});
        app.handle(&message.to_string(), STAFF).unwrap();
        let first_race = race_names(&app)[0].clone();
        let zip = backup(&app);

        add_driver(&app, "Bert");
        let message = json!({"type": "assign_lane", "lane": 0, "driver": null, "car": null});
        app.handle(&message.to_string(), STAFF).unwrap();
        let chosen = snapshot(&app)["race_profile"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        rename_race(&app, &chosen, "Renamed");
        fs::create_dir_all(folder.path().join("speech-cache")).unwrap();

        let staged = stage(&folder, zip);
        let mut updates = app.subscribe();
        let safety = app.restore(staged, SystemTime::now()).unwrap();

        assert_eq!(driver_names(&db), ["Anna"]);
        assert!(
            updates.try_recv().is_ok(),
            "the browsers see the restored data"
        );
        let state = snapshot(&app);
        assert_eq!(state["track"]["lanes"][0]["driver"]["name"], "Anna");
        assert!(race_names(&app).contains(&first_race));
        assert!(!race_names(&app).contains(&"Renamed".to_owned()));
        assert!(!folder.path().join("speech-cache").exists());

        // The safety backup holds what was there before.
        assert!(safety.starts_with("backups"));
        let other = tempfile::tempdir().unwrap();
        let before = slotpilot_store::stage_restore(
            other.path(),
            fs::File::open(folder.path().join(&safety)).unwrap(),
            &slotpilot_store::Limits::default(),
        )
        .unwrap();
        before.apply(other.path()).unwrap();
        let old = Database::open(&other.path().join(db::FILE_NAME)).unwrap();
        assert_eq!(old.drivers().unwrap().len(), 2);
    }

    fn choose(app: &App, display: Option<&str>, interface: Option<&str>) {
        let chosen = Appearance {
            display: display.map(str::to_owned),
            interface: interface.map(str::to_owned),
        };
        app.set_appearance(chosen, |_| Ok::<(), slotpilot_store::DbError>(()))
            .unwrap();
    }

    #[test]
    fn a_restored_backup_brings_its_theme_choice_and_a_new_revision() {
        let folder = tempfile::tempdir().unwrap();
        let (app, _db) = app_with_db_file(&folder);
        choose(&app, Some("slotpilot-neon"), None);
        let zip = backup(&app);
        choose(&app, Some("slotpilot-scanner"), Some("slotpilot-neon"));
        let before = status(&app)["appearance"].clone();
        assert_eq!(before["display"], "slotpilot-scanner");

        let mut updates = app.subscribe();
        app.restore(stage(&folder, zip), SystemTime::now()).unwrap();
        let after = status(&app)["appearance"].clone();
        assert_eq!(after["display"], "slotpilot-neon");
        assert_eq!(after["interface"], Value::Null);
        assert_ne!(after["revision"], before["revision"]);
        let told = sent_status(&mut updates).expect("the browsers hear of it");
        assert_eq!(told["appearance"], after);
    }

    /// The last status sent to every browser since the last call.
    fn sent_status(updates: &mut broadcast::Receiver<String>) -> Option<Value> {
        std::iter::from_fn(|| updates.try_recv().ok())
            .map(|text| serde_json::from_str::<Value>(&text).unwrap())
            .filter(|message| message["type"] == "status")
            .last()
    }

    #[test]
    fn the_revision_starts_at_the_start_and_changes_with_each_change_of_the_look() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_millis(1_766_000_000_123);
        assert_eq!(first_revision(start), 1_766_000_000_123);
        let (app, _events, _folder) = app();
        let first = app.appearance().revision;
        app.themes_changed();
        let second = app.appearance().revision;
        assert_ne!(second, first);
        choose(&app, Some("club/colours"), Some("club/night"));
        app.package_deleted("other").unwrap();
        app.package_deleted("clu").unwrap();
        assert_eq!(app.appearance().display.as_deref(), Some("club/colours"));
        let third = app.appearance().revision;
        app.package_deleted("club").unwrap();
        let notice = app.appearance();
        assert_eq!((notice.display, notice.interface), (None, None));
        assert_ne!(notice.revision, third);
        assert_eq!(
            app.roster().db().appearance().unwrap(),
            Appearance::default()
        );
    }

    #[test]
    fn a_backup_is_not_restored_while_something_runs() {
        let folder = tempfile::tempdir().unwrap();
        let (app, db) = app_with_db_file(&folder);
        let zip = backup(&app);
        add_driver(&app, "Bert");
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        let staged = stage(&folder, zip);
        assert!(matches!(
            app.restore(staged, SystemTime::now()),
            Err(RestoreError::NotInSetup)
        ));
        assert_eq!(driver_names(&db), ["Bert"]);
        assert!(!folder.path().join(BACKUPS_FOLDER).exists());
    }

    #[test]
    fn safety_backups_made_in_the_same_second_get_their_own_names() {
        let folder = tempfile::tempdir().unwrap();
        let (app, _db) = app_with_db_file(&folder);
        let now = SystemTime::now();
        let first = app.restore(stage(&folder, backup(&app)), now).unwrap();
        let second = app.restore(stage(&folder, backup(&app)), now).unwrap();
        assert_ne!(first, second);
        assert!(folder.path().join(first).is_file());
        assert!(folder.path().join(second).is_file());
    }

    #[test]
    fn setup_choices_survive_a_restart_of_the_service() {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = app_on(&folder, db.clone());
        choose_heats(&app, &folder);
        let anna = add_driver(&app, "Anna");
        let bert = add_driver(&app, "Bert");
        let carl = add_driver(&app, "Carl");
        let set = json!({"type": "set_entrants", "entrants": [
            {"driver": carl, "car": null},
            {"driver": anna, "car": null},
            {"driver": bert, "car": null},
        ]});
        app.handle(&set.to_string(), STAFF).unwrap();
        app.handle(r#"{"type":"set_start_order","order":"manual"}"#, STAFF)
            .unwrap();
        drop(app);

        // Bert was deleted while the service was down.
        let photos = Photos::new(folder.path());
        db.lock()
            .unwrap()
            .delete_driver(DriverId(bert), &photos)
            .unwrap();
        let (app, _events) = app_on(&folder, db.clone());
        let state = snapshot(&app);
        assert_eq!(state["race_profile"]["id"], "heats");
        assert_eq!(state["meeting"]["order"], "manual");
        assert_eq!(entrant_names(&app), ["Carl", "Anna"]);

        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
            .unwrap();
        drop(app);
        let (app, _events) = app_on(&folder, db);
        assert_eq!(snapshot(&app)["kind"], "practice");
    }

    #[test]
    fn a_mini_race_is_set_up_by_race_control_and_survives_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = app_on(&folder, db.clone());
        let set = json!({"type": "set_mini", "mini": {
            "length": {"kind": "time", "duration_s": 120},
            "fuel_per_lap": 4,
            "start_lights": false,
        }});
        assert_eq!(
            app.handle(&set.to_string(), None),
            Err(ErrorCode::Unauthorized)
        );
        app.handle(&set.to_string(), STAFF).unwrap();
        app.handle(r#"{"type":"select_kind","kind":"mini"}"#, STAFF)
            .unwrap();
        let zero = json!({"type": "set_mini", "mini": {"length": {"kind": "laps", "laps": 0}}});
        assert_eq!(
            app.handle(&zero.to_string(), STAFF),
            Err(ErrorCode::Invalid)
        );
        drop(app);

        let (app, _events) = app_on(&folder, db);
        let state = snapshot(&app);
        assert_eq!(state["kind"], "mini");
        assert_eq!(
            state["mode"],
            json!({"kind": "time", "duration_ms": 120_000})
        );
        assert_eq!(state["fuel"], true);
        assert_eq!(status(&app)["mini"]["fuel_per_lap"], 4.0);
    }

    #[test]
    fn speech_settings_reach_every_browser_and_survive_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = app_on(&folder, db.clone());
        assert_eq!(
            status(&app)["speech"],
            json!({"output": "auto", "muted": [], "short": [], "prepare": true, "voices": {}})
        );
        let mut updates = app.subscribe();
        let settings = SpeechSettings {
            output: SpeechOutput::Server,
            muted: ["fastest_lap".to_owned()].into(),
            short: ["finished".to_owned()].into(),
            prepare: false,
            voices: [("de".to_owned(), "espeak-ng".to_owned())].into(),
            ..SpeechSettings::default()
        };
        app.set_speech_settings(settings.clone()).unwrap();
        assert_eq!(app.speech_settings(), settings);
        let sent: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(sent["type"], "status");
        assert_eq!(
            sent["speech"],
            json!({"output": "server", "muted": ["fastest_lap"], "short": ["finished"], "prepare": false,
                   "voices": {"de": "espeak-ng"}})
        );
        drop(app);
        let (app, _events) = app_on(&folder, db);
        assert_eq!(app.speech_settings(), settings);
        assert_eq!(status(&app)["speech"]["output"], "server");
    }

    #[test]
    fn the_track_power_is_switched_when_it_changes() {
        let (app, events, _folder) = app();
        let lanes = snapshot(&app)["track"]["lanes"].as_array().unwrap().len();
        assert_eq!(app.sim.power(), vec![true; lanes]);
        assert_eq!(app.sim.drive(), Some(Drive::Free));
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(app.sim.power(), vec![true; lanes]);
        assert_eq!(app.sim.drive(), Some(Drive::Free));

        // A chaos button stops the track.
        app.handle(r#"{"type":"sim_chaos","lane":1}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        let state = snapshot(&app);
        assert_eq!(state["state"], "paused");
        assert_eq!(state["track_power"], false);
        assert_eq!(app.sim.power(), vec![false; lanes]);
        assert_eq!(app.sim.drive(), Some(Drive::Halted));
        app.handle(r#"{"type":"resume"}"#, STAFF).unwrap();
        assert_eq!(app.sim.drive(), Some(Drive::Free));
        assert_eq!(
            app.handle(r#"{"type":"sim_chaos","lane":0}"#, None),
            Err(ErrorCode::Unauthorized)
        );
    }

    #[test]
    fn a_simulated_chaos_switch_toggles() {
        let (app, events, folder) = app();
        fs::write(folder.path().join("tracks/switch.json"), SWITCH_TRACK).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"switch"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"sim_chaos","lane":0}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        let state = snapshot(&app);
        assert_eq!(state["state"], "paused");
        assert_eq!(state["chaos_switches"], json!([0]));
        assert_eq!(
            app.handle(r#"{"type":"resume"}"#, STAFF),
            Err(ErrorCode::ChaosSwitchOn)
        );
        app.handle(r#"{"type":"sim_chaos","lane":0}"#, STAFF)
            .unwrap();
        app.main_event(events.try_recv().unwrap());
        let state = snapshot(&app);
        assert_eq!(state["state"], "running");
        assert_eq!(state["chaos_switches"], json!([]));
        // Lane 2's chaos input is a button.
        app.handle(r#"{"type":"sim_chaos","lane":1}"#, STAFF)
            .unwrap();
        assert!(matches!(
            events.try_recv().unwrap(),
            TrackEvent::Chaos { lane: Some(1), .. }
        ));
    }

    #[test]
    fn simulated_timing_points_come_in_turn_with_the_speed_trap() {
        let (app, events, folder) = app();
        fs::write(folder.path().join("tracks/timed.json"), TIMED_TRACK).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"timed"}"#, STAFF)
            .unwrap();
        let sent = || {
            app.handle(r#"{"type":"sim_sector","lane":0}"#, STAFF)
                .unwrap();
            let mut got = Vec::new();
            while let Ok(event) = events.try_recv() {
                got.push(match event {
                    TrackEvent::Sector { sector, .. } => format!("point {sector}"),
                    TrackEvent::SpeedTrap { entered, at, .. } => {
                        // Within 60 to 140 ms, less right after the
                        // clock began.
                        let took = at.since(entered).unwrap().as_millis();
                        assert!(took < 140, "{took}");
                        "trap".to_owned()
                    }
                    other => format!("{other:?}"),
                });
            }
            got
        };
        assert_eq!(sent(), ["point 1", "trap"]);
        assert_eq!(sent(), ["point 2", "trap"]);
        assert_eq!(sent(), ["point 1", "trap"]);
        // A pass at start/finish begins again with timing point 1.
        app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF)
            .unwrap();
        while events.try_recv().is_ok() {}
        assert_eq!(sent(), ["point 1", "trap"]);
        // Lane 2 has neither.
        app.handle(r#"{"type":"sim_sector","lane":1}"#, STAFF)
            .unwrap();
        assert!(events.try_recv().is_err());
        assert_eq!(
            app.handle(r#"{"type":"sim_sector","lane":2}"#, STAFF),
            Err(ErrorCode::UnknownLane)
        );
        assert_eq!(
            app.handle(r#"{"type":"sim_sector","lane":0}"#, None),
            Err(ErrorCode::Unauthorized)
        );
    }

    /// A simulated track whose lane 1 has two timing points and a speed
    /// trap of sensors.
    const TIMED_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Timed",
        "grid": "past_line",
        "devices": [{"id": "sim", "name": "Simulator", "main": true,
                     "connection": {"kind": "simulator"}}],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05, "timing_points": [{}, {}],
             "speed_trap": {"kind": "sensors", "distance_cm": 40}},
            {"color": "#ef4444", "min_lap_s": 0.05}
        ]
    }"##;

    /// A simulated track whose lane 1 has a chaos switch.
    const SWITCH_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Switch",
        "grid": "past_line",
        "devices": [{"id": "sim", "name": "Simulator", "main": true,
                     "connection": {"kind": "simulator"}}],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05,
             "chaos_button": {"device": "sim", "input": 3, "active": "low", "kind": "switch"}},
            {"color": "#ef4444", "min_lap_s": 0.05}
        ]
    }"##;

    /// A simulated track with a relay on lane 1 only.
    const RELAY_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Relays",
        "grid": "past_line",
        "devices": [{"id": "sim", "name": "Simulator", "main": true,
                     "connection": {"kind": "simulator"}}],
        "lanes": [
            {"color": "#3b82f6", "min_lap_s": 0.05,
             "power": {"device": "sim", "output": 3, "on": "high"}},
            {"color": "#ef4444", "min_lap_s": 0.05}
        ]
    }"##;

    #[test]
    fn admins_switch_relays_in_setup_to_test_the_wiring() {
        let (app, _events, folder) = app();
        fs::write(folder.path().join("tracks/relays.json"), RELAY_TRACK).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"relays"}"#, STAFF)
            .unwrap();
        assert!(app.diagnostics().can_switch);
        assert_eq!(app.set_lane_power(0, false), Ok(()));
        assert_eq!(app.sim.power(), vec![false, true]);
        assert_eq!(app.diagnostics().power, vec![false, true]);
        assert_eq!(app.set_lane_power(1, false), Err(PowerTestError::NoRelay));
        assert_eq!(
            app.set_lane_power(2, false),
            Err(PowerTestError::UnknownLane)
        );
        // Other changes in setup leave the relay as it was switched.
        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
            .unwrap();
        assert_eq!(app.sim.power(), vec![false, true]);
        // The start hands the power back to the race.
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(app.sim.power(), vec![true, true]);
        assert!(!app.diagnostics().can_switch);
        assert_eq!(
            app.set_lane_power(0, false),
            Err(PowerTestError::NotInSetup)
        );
    }

    /// The relay goes off as time passes, without another track event, and
    /// comes back with the setup.
    #[test]
    fn the_relay_of_a_finished_lane_goes_off_as_time_passes() {
        let (app, events, folder) = app();
        fs::write(folder.path().join("tracks/relays.json"), RELAY_TRACK).unwrap();
        let mut profile = slotpilot_store::RaceProfile::from_json(
            "off",
            &fs::read_to_string(folder.path().join("races/laps-10.json")).unwrap(),
        )
        .unwrap();
        profile.rules.mode = slotpilot_core::RaceMode::Laps(1);
        profile.start_lights = None;
        profile.lane_off_at_finish = Some(Duration::from_millis(200));
        fs::write(folder.path().join("races/off.json"), profile.to_json()).unwrap();
        for message in [
            r#"{"type":"reload_profiles"}"#,
            r#"{"type":"select_track","id":"relays"}"#,
            r#"{"type":"select_race","id":"off"}"#,
            r#"{"type":"start"}"#,
        ] {
            app.handle(message, STAFF).unwrap();
        }
        std::thread::sleep(Duration::from_millis(80));
        // Where the cars start decides how many passes a lap takes.
        for _ in 0..2 {
            app.handle(r#"{"type":"sim_pass","lane":0}"#, STAFF)
                .unwrap();
            app.main_event(events.try_recv().unwrap());
            std::thread::sleep(Duration::from_millis(80));
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while app.sim.power() != [false, true] {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
            app.tick();
        }
        let state = snapshot(&app);
        assert_eq!(state["state"], "running");
        assert_eq!(state["track_power"], true);
        assert_eq!(state["power_cut"], json!([0]));
        app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
        assert_eq!(app.sim.power(), vec![true, true]);
    }

    type LedBoard = Arc<Mutex<slotpilot_cc_adalight::fake::FakeState>>;

    /// `app` on a simulated track with an LED light on a fake board, whose
    /// state comes out of the channel each time it is opened.
    fn app_with_led_light(
        change: impl FnOnce(String) -> String,
    ) -> (App, TempDir, std::sync::mpsc::Receiver<LedBoard>) {
        let (app, _events, folder) = app();
        let (sender, boards) = std::sync::mpsc::channel();
        let thread_app = app.clone();
        app.links().spawn_with(move |_id, link| {
            let (app, link) = (thread_app.clone(), link.clone());
            let open = crate::connector::tests::fake_led_opener(sender.clone());
            std::thread::spawn(move || {
                let (sim, simulator) = Simulator::new(SIMULATOR_LANES);
                crate::connector::run(
                    &link,
                    &app,
                    &sim,
                    &simulator.into(),
                    open,
                    Duration::from_millis(50),
                );
            });
        });
        let track = change(crate::connector::tests::led_track().to_json());
        fs::write(folder.path().join("tracks/leds.json"), track).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"leds"}"#, STAFF)
            .unwrap();
        (app, folder, boards)
    }

    fn led_id() -> DeviceId {
        DeviceId::new("leds").unwrap()
    }

    /// Waits until the board's LEDs, in the order they are wired, show
    /// `colors`: `r`, `g`, `y` or `.`.
    fn wait_for_leds(app: &App, board: &LedBoard, colors: &str) {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            app.switch_lights();
            let shown: String =
                board
                    .lock()
                    .unwrap()
                    .frames
                    .last()
                    .map_or_else(String::new, |frame| {
                        frame
                            .iter()
                            .map(|led| match led {
                                [0, 0, 0] => '.',
                                [_, 0, 0] => 'r',
                                [0, _, 0] => 'g',
                                _ => 'y',
                            })
                            .collect()
                    });
            if shown == colors {
                return;
            }
            assert!(Instant::now() < until, "{shown} instead of {colors}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn an_led_light_follows_the_start_and_needs_no_clock() {
        // Even one that pauses the race does not wait for a clock.
        let (app, _folder, boards) = app_with_led_light(|track| {
            let pausing = track.replace("\"on_failure\": \"warn\"", "\"on_failure\": \"pause\"");
            assert_ne!(pausing, track);
            pausing
        });
        let board = boards.recv_timeout(Duration::from_secs(5)).unwrap();
        let status = wait_for_status(&app, all_connected);
        assert_eq!(status["devices"][1]["kind"], "adalight");
        assert_eq!(status["devices"][1]["clock"], "none");
        assert_eq!(status["devices"][1]["port"], "COM7");
        assert_eq!(status["devices"][0]["start_lights"], json!([]));
        assert_eq!(
            status["devices"][1]["start_lights"],
            json!([{"type": "f1", "lamps": ["red_1", "red_2", "green", "yellow"]}])
        );
        let device = &app.diagnostics().devices[1];
        assert_eq!((device.clock_ms, device.test_lamp), (None, None));
        let info = device.info.as_ref().unwrap();
        assert_eq!(info.firmware.as_deref(), Some("WLED 0.15.0"));
        wait_for_leds(&app, &board, "......");
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        wait_for_snapshot(&app, |s| s["state"] == "running");
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        app.links().stop();
    }

    #[test]
    fn the_lamps_of_an_led_light_are_tested_in_setup_only() {
        let (app, _folder, boards) = app_with_led_light(|track| track);
        let board = boards.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_for_status(&app, all_connected);
        assert!(app.diagnostics().can_test_lamps);
        let lamp = || app.diagnostics().devices[1].test_lamp;
        for (test, colors) in [
            (Some(LampDto::Red1), "...r.."),
            (Some(LampDto::Red2), "....r."),
            (Some(LampDto::Red3), "......"),
            (Some(LampDto::Green), "..gg.."),
            (Some(LampDto::Yellow), "y....."),
            (None, "......"),
        ] {
            assert_eq!(app.test_lamp(&led_id(), test), Ok(()));
            wait_for_leds(&app, &board, colors);
            assert_eq!(lamp(), test);
        }
        // Other changes in setup leave the lamp lit.
        app.test_lamp(&led_id(), Some(LampDto::Green)).unwrap();
        app.handle(r#"{"type":"select_kind","kind":"practice"}"#, STAFF)
            .unwrap();
        assert_eq!(lamp(), Some(LampDto::Green));
        assert_eq!(
            app.test_lamp(&DeviceId::new("sim").unwrap(), None),
            Err(LampTestError::Unsupported)
        );
        // The start hands the lights back to the race.
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(lamp(), None);
        assert!(!app.diagnostics().can_test_lamps);
        assert_eq!(
            app.test_lamp(&led_id(), Some(LampDto::Green)),
            Err(LampTestError::NotInSetup)
        );
        app.links().stop();
    }

    #[test]
    fn the_ambers_of_a_drag_tree_are_tested_one_by_one() {
        // A drag tree: its one red is the first, three ambers, a green.
        let (app, _folder, boards) = app_with_led_light(|track| {
            let mut track: serde_json::Value = serde_json::from_str(&track).unwrap();
            let light = &mut track["devices"][1]["start_lights"][0];
            light["type"] = json!("drag_tree");
            light["red"] = json!([[1]]);
            light["ambers"] = json!([[2], [3], [5]]);
            light["green"] = json!([4]);
            light.as_object_mut().unwrap().remove("yellow");
            track.to_string()
        });
        let board = boards.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_for_status(&app, all_connected);
        // Wired: 6 5 4, then 1 2 3.
        for (test, colors) in [
            (Some(LampDto::Red1), "...r.."),
            (Some(LampDto::Amber1), "....y."),
            (Some(LampDto::Amber2), ".....y"),
            (Some(LampDto::Amber3), ".y...."),
            (Some(LampDto::Green), "..g..."),
            (Some(LampDto::Yellow), "......"),
        ] {
            assert_eq!(app.test_lamp(&led_id(), test), Ok(()));
            wait_for_leds(&app, &board, colors);
            assert_eq!(app.diagnostics().devices[1].test_lamp, test);
        }
        let json = serde_json::to_value([LampDto::Amber1, LampDto::Amber3]).unwrap();
        assert_eq!(json, json!(["amber_1", "amber_3"]));
        app.links().stop();
    }

    #[test]
    fn an_unplugged_led_light_that_only_warns_leaves_the_race_running() {
        let (app, _folder, boards) = app_with_led_light(|track| track);
        let board = boards.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_for_status(&app, all_connected);
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        wait_for_snapshot(&app, |s| s["state"] == "running");
        board.lock().unwrap().unplugged = true;
        // It is found out with the next picture, and opened again.
        boards.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_for_status(&app, all_connected);
        assert_eq!(snapshot(&app)["state"], "running");
        app.links().stop();
    }

    #[test]
    fn diagnostics_show_the_track_the_controller_and_its_clock() {
        let (app, _events, _folder) = app();
        let diagnostics = app.diagnostics();
        assert_eq!(diagnostics.track.id, "standard");
        let [main] = &diagnostics.devices[..] else {
            panic!("one device: {:?}", diagnostics.devices);
        };
        assert_eq!(main.device.kind, ControllerKind::Simulator);
        assert_eq!(main.device.state, DeviceState::Connected);
        assert!(main.clock_ms.is_some());
        assert!(main.info.is_some());
        // The simulator has no inputs or outputs, the track no relays.
        assert_eq!(main.io, None);
        assert_eq!(diagnostics.power, vec![true, true]);
        assert!(!diagnostics.can_switch);
    }

    /// A simulated track with a second device that nothing is wired to.
    const TWO_DEVICES_TRACK: &str = r##"{
        "format": "slotpilot.track", "version": 2, "name": "Two devices",
        "grid": "past_line",
        "devices": [{"id": "sim", "name": "Simulator", "main": true,
                     "connection": {"kind": "simulator"}},
                    {"id": "relays", "name": "Relays", "on_failure": "warn",
                     "connection": {"kind": "osrp_tcp", "host": "10.0.0.5"}}],
        "lanes": [{"color": "#3b82f6", "min_lap_s": 0.05},
                  {"color": "#ef4444", "min_lap_s": 0.05}]
    }"##;

    #[test]
    fn further_devices_of_the_track_are_listed_with_their_connections() {
        let (app, _events, folder) = app();
        fs::write(folder.path().join("tracks/two.json"), TWO_DEVICES_TRACK).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_track","id":"two"}"#, STAFF)
            .unwrap();
        let devices = &status(&app)["devices"];
        assert_eq!(devices[0]["id"], "sim");
        assert_eq!(devices[0]["state"], "connected");
        assert_eq!(
            devices[1],
            json!({
                "id": "relays", "name": "Relays", "kind": "osrp_tcp", "main": false,
                "on_failure": "warn", "state": "connecting", "error": null, "detail": null,
                "port": null, "box_number": null, "address": "10.0.0.5:7350", "uid": null,
                "clock": "syncing", "timing_inputs": false, "accuracy_ms": null,
                "found_config": null, "start_lights": []
            })
        );
        // A device that only warns when it fails does not hold the start.
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();

        let diagnostics = app.diagnostics();
        let [main, relays] = &diagnostics.devices[..] else {
            panic!("two devices: {:?}", diagnostics.devices);
        };
        assert!(main.device.main && main.clock_ms.is_some() && main.info.is_some());
        assert_eq!(relays.device.state, DeviceState::Connecting);
        assert_eq!(
            (relays.clock_ms, &relays.io, &relays.info),
            (None, &None, &None)
        );
    }

    #[test]
    fn diagnostics_show_the_inputs_and_outputs_of_the_legacy_due() {
        let (app, _events, folder) = app();
        let (opener, boards) = crate::connector::tests::fake_legacy_due_opener();
        let (sim, simulator) = Simulator::new(SIMULATOR_LANES);
        let thread_app = app.clone();
        let thread = std::thread::spawn(move || {
            crate::connector::run(
                &thread_app.link(),
                &thread_app,
                &sim,
                &simulator.into(),
                opener,
                Duration::from_millis(50),
            );
        });
        choose_legacy_due_track(&app, &folder);
        let board = boards.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_for_status(&app, |s| s["devices"][0]["state"] == "connected");
        board.lock().unwrap().inputs = slotpilot_cc_legacy::due::fake::IDLE & !0b10;
        assert_eq!(app.set_lane_power(1, false), Ok(()));
        wait_for_legacy_due(&board, |b| b.outputs.last() == Some(&0b0100));
        let deadline = Instant::now() + Duration::from_secs(5);
        let io = loop {
            let io = app.diagnostics().devices[0].io.clone().unwrap();
            if !io.inputs[1] && !io.outputs[3] {
                break io;
            }
            assert!(Instant::now() < deadline, "inputs not shown: {io:?}");
            std::thread::sleep(Duration::from_millis(2));
        };
        assert_eq!((io.inputs.len(), io.outputs.len()), (32, 15));
        assert_eq!(io.outputs[..4], [false, false, true, false]);
        app.link().stop();
        thread.join().unwrap();
    }

    #[test]
    fn everyone_may_call_chaos_but_only_race_control_resumes() {
        let (app, _events, _folder) = app();
        let chaos = r#"{"type":"chaos"}"#;
        assert_eq!(app.handle(chaos, None), Err(ErrorCode::NotAllowed));
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(app.handle(chaos, None), Ok(()));
        assert_eq!(snapshot(&app)["state"], "paused");
        let resume = r#"{"type":"resume"}"#;
        assert_eq!(app.handle(resume, None), Err(ErrorCode::Unauthorized));
        assert_eq!(app.handle(resume, STAFF), Ok(()));
        assert_eq!(snapshot(&app)["state"], "running");
        assert_eq!(
            app.handle(r#"{"type":"pause"}"#, None),
            Err(ErrorCode::Unauthorized)
        );
    }

    #[test]
    fn race_control_chooses_practice_or_qualifying() {
        let (app, _events, _folder) = app();
        let message = r#"{"type":"select_kind","kind":"practice"}"#;
        assert_eq!(app.handle(message, None), Err(ErrorCode::Unauthorized));
        assert_eq!(app.handle(message, STAFF), Ok(()));
        assert_eq!(snapshot(&app)["kind"], "practice");
        app.handle(r#"{"type":"select_kind","kind":"qualifying"}"#, STAFF)
            .unwrap();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(app.handle(r#"{"type":"end_run"}"#, STAFF), Ok(()));
        assert_eq!(snapshot(&app)["state"], "over");
    }

    #[test]
    fn race_control_assigns_drivers_and_cars_to_lanes() {
        let (app, _events, _folder) = app();
        let anna = add_driver(&app, "Anna");
        let car = app
            .roster()
            .db()
            .create_car(&CarInput {
                name: "BMW M4".into(),
                ..CarInput::default()
            })
            .unwrap()
            .id
            .0;
        let mut updates = app.subscribe();
        let message = json!({"type": "assign_lane", "lane": 1, "driver": anna, "car": car});
        assert_eq!(app.handle(&message.to_string(), STAFF), Ok(()));
        assert!(updates.try_recv().is_ok());
        let lane = snapshot(&app)["track"]["lanes"][1].clone();
        assert_eq!(lane["driver"]["name"], "Anna");
        assert_eq!(lane["car"]["name"], "BMW M4");

        // Clearing the lane again.
        let message = json!({"type": "assign_lane", "lane": 1, "driver": null, "car": null});
        assert_eq!(app.handle(&message.to_string(), STAFF), Ok(()));
        assert_eq!(snapshot(&app)["track"]["lanes"][1]["driver"], Value::Null);
    }

    /// Adds a race profile driven in heats and chooses it.
    fn choose_heats(app: &App, folder: &TempDir) {
        let mut profile = slotpilot_store::RaceProfile::from_json(
            "heats",
            &fs::read_to_string(folder.path().join("races/laps-10.json")).unwrap(),
        )
        .unwrap();
        profile.name = "Heats".into();
        profile.meeting = Some(slotpilot_core::MeetingFormat::Rotation {
            rotation: slotpilot_core::LaneRotation::Sequential,
        });
        fs::write(folder.path().join("races/heats.json"), profile.to_json()).unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"select_race","id":"heats"}"#, STAFF)
            .unwrap();
    }

    fn entrant_names(app: &App) -> Vec<String> {
        snapshot(app)["meeting"]["entrants"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["driver"]["name"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn race_control_chooses_the_drivers_of_a_race_in_heats() {
        let (app, _events, folder) = app();
        assert_eq!(snapshot(&app)["meeting"], Value::Null);
        choose_heats(&app, &folder);
        let anna = add_driver(&app, "Anna");
        let bert = add_driver(&app, "Bert");
        let carl = add_driver(&app, "Carl");
        let set = json!({"type": "set_entrants", "entrants": [
            {"driver": carl, "car": null},
            {"driver": anna, "car": null},
            {"driver": bert, "car": null},
        ]})
        .to_string();
        assert_eq!(app.handle(&set, None), Err(ErrorCode::Unauthorized));
        assert_eq!(app.handle(&set, STAFF), Ok(()));
        let manual = r#"{"type":"set_start_order","order":"manual"}"#;
        assert_eq!(app.handle(manual, STAFF), Ok(()));
        assert_eq!(entrant_names(&app), ["Carl", "Anna", "Bert"]);
        assert_eq!(snapshot(&app)["meeting"]["order"], "manual");
        assert_eq!(app.handle(r#"{"type":"draw_start_order"}"#, STAFF), Ok(()));
        assert_eq!(snapshot(&app)["meeting"]["order"], "random");
        assert_eq!(entrant_names(&app).len(), 3);

        let unknown = json!({"type": "set_entrants", "entrants": [{"driver": 99, "car": null}]});
        assert_eq!(
            app.handle(&unknown.to_string(), STAFF),
            Err(ErrorCode::UnknownDriver)
        );
        let unknown = json!({"type": "set_entrants", "entrants": [{"driver": anna, "car": 99}]});
        assert_eq!(
            app.handle(&unknown.to_string(), STAFF),
            Err(ErrorCode::UnknownCar)
        );

        // Renamed and deleted drivers show up at the next refresh.
        app.roster()
            .db()
            .update_driver(DriverId(anna), &DriverInput::named("Anna Berg", "BER"))
            .unwrap();
        app.roster()
            .db()
            .delete_driver(DriverId(bert), app.roster().photos())
            .unwrap();
        app.refresh_lanes();
        let mut names = entrant_names(&app);
        names.sort();
        assert_eq!(names, ["Anna Berg", "Carl"]);

        assert_eq!(app.handle(r#"{"type":"start"}"#, STAFF), Ok(()));
        assert_eq!(snapshot(&app)["meeting"]["current_heat"], 0);
        assert_eq!(app.handle(r#"{"type":"discard_heat"}"#, STAFF), Ok(()));
        assert_eq!(snapshot(&app)["state"], "between_runs");
        assert_eq!(app.handle(&set, STAFF), Err(ErrorCode::NotAllowed));
    }

    #[test]
    fn a_race_in_heats_without_drivers_is_refused() {
        let (app, _events, folder) = app();
        choose_heats(&app, &folder);
        assert_eq!(
            app.handle(r#"{"type":"start"}"#, STAFF),
            Err(ErrorCode::NoEntrants)
        );
    }

    #[test]
    fn assigning_unknown_drivers_cars_or_lanes_is_refused() {
        let (app, _events, _folder) = app();
        let assign = |lane: usize, driver: Option<i64>, car: Option<i64>| {
            let message =
                json!({"type": "assign_lane", "lane": lane, "driver": driver, "car": car});
            app.handle(&message.to_string(), STAFF)
        };
        assert_eq!(assign(0, Some(9), None), Err(ErrorCode::UnknownDriver));
        assert_eq!(assign(0, None, Some(9)), Err(ErrorCode::UnknownCar));
        assert_eq!(
            assign(slotpilot_store::MAX_LANES, None, None),
            Err(ErrorCode::UnknownLane)
        );
    }

    #[test]
    fn lanes_are_assigned_only_before_the_start_and_by_race_control() {
        let (app, _events, _folder) = app();
        let anna = add_driver(&app, "Anna");
        let message = json!({"type": "assign_lane", "lane": 0, "driver": anna, "car": null});
        assert_eq!(
            app.handle(&message.to_string(), None),
            Err(ErrorCode::Unauthorized)
        );
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(
            app.handle(&message.to_string(), STAFF),
            Err(ErrorCode::NotAllowed)
        );
    }

    #[test]
    fn the_snapshot_shows_assignments_made_before_the_service_started() {
        let (app, _events, _folder) = app();
        let anna = add_driver(&app, "Anna");
        app.roster()
            .db()
            .set_lane_assignment(0, &LaneAssignment::single(Some(DriverId(anna)), None))
            .unwrap();
        // Changes made outside the WebSocket show up after a refresh.
        assert_eq!(snapshot(&app)["track"]["lanes"][0]["driver"], Value::Null);
        app.refresh_lanes();
        assert_eq!(
            snapshot(&app)["track"]["lanes"][0]["driver"]["name"],
            "Anna"
        );
    }

    pub(crate) fn status(app: &App) -> Value {
        let status: Value = serde_json::from_str(&app.status_json()).unwrap();
        assert_eq!(status["type"], "status");
        status
    }

    pub(crate) fn snapshot(app: &App) -> Value {
        let snapshot: Value = serde_json::from_str(&app.snapshot_json()).unwrap();
        assert_eq!(snapshot["type"], "snapshot");
        snapshot
    }

    /// The kinds of the messages sent to every browser since the last
    /// call.
    fn sent(updates: &mut broadcast::Receiver<String>) -> Vec<String> {
        std::iter::from_fn(|| updates.try_recv().ok())
            .map(|text| {
                let message: Value = serde_json::from_str(&text).unwrap();
                message["type"].as_str().unwrap().to_owned()
            })
            .collect()
    }

    async fn next(feed: &mut Feed) -> Value {
        serde_json::from_str(&feed.next().await.unwrap()).unwrap()
    }

    #[tokio::test]
    async fn a_browser_gets_the_status_and_then_the_snapshot() {
        let (app, _events, _folder) = app();
        let mut feed = app.feed();
        let status = next(&mut feed).await;
        assert_eq!(status["type"], "status");
        assert_eq!(status["devices"][0]["kind"], "simulator");
        assert_eq!(status["speech"]["output"], "auto");
        assert_eq!(status["recovery"], Value::Null);
        assert_eq!(status["mini"]["length"]["kind"], "laps");
        assert!(status["penalty_rules"]["catalog"].is_array());
        assert_eq!(status["profiles"]["tracks"][0]["id"], "standard");
        let snapshot = next(&mut feed).await;
        assert_eq!(snapshot["type"], "snapshot");
        // What the status carries is no part of the snapshot.
        for field in [
            "speech",
            "controller",
            "recovery",
            "mini",
            "penalty_rules",
            "profiles",
        ] {
            assert!(snapshot.get(field).is_none(), "{field} in {snapshot}");
        }
        assert!(feed.updates.try_recv().is_err());
    }

    #[test]
    fn the_status_is_sent_again_only_when_it_changes() {
        let (app, _events, folder) = app();
        let mut updates = app.subscribe();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(sent(&mut updates), ["snapshot", "announcements"]);
        app.tick();
        app.tick();
        assert_eq!(sent(&mut updates), ["snapshot", "snapshot"]);

        // The controller's connection.
        app.link().suspend(true);
        app.tick();
        assert_eq!(sent(&mut updates), ["status", "snapshot"]);
        assert_eq!(status(&app)["devices"][0]["state"], "testing");
        app.link().suspend(false);
        app.tick();
        assert_eq!(sent(&mut updates), ["status", "snapshot"]);
        app.tick();
        assert_eq!(sent(&mut updates), ["snapshot"]);

        // The speech settings.
        let settings = SpeechSettings {
            output: SpeechOutput::Browser,
            ..app.speech_settings()
        };
        app.set_speech_settings(settings.clone()).unwrap();
        assert_eq!(sent(&mut updates), ["status", "snapshot"]);
        app.set_speech_settings(settings).unwrap();
        assert_eq!(sent(&mut updates), ["snapshot"]);

        // The profile lists, back in setup.
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
        sent(&mut updates);
        fs::copy(
            folder.path().join("races/laps-10.json"),
            folder.path().join("races/copy.json"),
        )
        .unwrap();
        app.handle(r#"{"type":"reload_profiles"}"#, STAFF).unwrap();
        assert_eq!(sent(&mut updates), ["status", "snapshot"]);
        let races = &status(&app)["profiles"]["races"];
        assert!(races.as_array().unwrap().iter().any(|r| r["id"] == "copy"));

        // The mini race's settings.
        let mini = json!({"type": "set_mini", "mini": {"length": {"kind": "laps", "laps": 3}}});
        app.handle(&mini.to_string(), STAFF).unwrap();
        assert_eq!(sent(&mut updates), ["status", "snapshot"]);
        assert_eq!(status(&app)["mini"]["length"]["laps"], 3);
    }

    #[tokio::test]
    async fn a_browser_that_missed_messages_gets_the_status_again() {
        let (app, _events, _folder) = app();
        let mut feed = app.feed();
        assert_eq!(next(&mut feed).await["type"], "status");
        assert_eq!(next(&mut feed).await["type"], "snapshot");
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        // More than the channel holds for a browser that does not read.
        for _ in 0..100 {
            app.tick();
        }
        let status = next(&mut feed).await;
        assert_eq!(status["type"], "status");
        assert!(feed.missed() > 30, "{}", feed.missed());
        let snapshot = next(&mut feed).await;
        assert_eq!(snapshot["type"], "snapshot");
        assert_eq!(snapshot["state"], "running");
        // And whether a replay plays on every display, which ended meanwhile.
        let replay = next(&mut feed).await;
        assert_eq!(replay["type"], "replay");
        assert_eq!(replay["replay"], Value::Null);
        // Then what is sent from now on, not the messages still queued.
        assert!(feed.updates.try_recv().is_err());
        app.tick();
        assert_eq!(next(&mut feed).await["type"], "snapshot");
        assert!(feed.updates.try_recv().is_err());
    }

    #[test]
    fn commands_change_the_race_and_are_published() {
        let (app, _events, _folder) = app();
        let mut updates = app.subscribe();
        assert_eq!(snapshot(&app)["state"], "setup");
        assert!(!app.is_live());
        assert_eq!(app.handle(r#"{"type":"start"}"#, STAFF), Ok(()));
        assert_eq!(snapshot(&app)["state"], "running");
        assert!(app.is_live());
        let published: Value = serde_json::from_str(&updates.try_recv().unwrap()).unwrap();
        assert_eq!(published["state"], "running");
    }

    #[test]
    fn the_start_lights_count_down_live() {
        let folder = tempfile::tempdir().unwrap();
        let races = folder.path().join("races");
        std::fs::create_dir(&races).unwrap();
        std::fs::write(
            races.join("lights.json"),
            r#"{"format": "slotpilot.race", "version": 1, "name": "Lights",
                "mode": {"kind": "laps", "laps": 10}, "finish": "each_driver",
                "pause": {"running_lap": "continue", "race_clock": "runs"},
                "start_lights": {}}"#,
        )
        .unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = app_on(&folder, db);
        assert_eq!(app.handle(r#"{"type":"start"}"#, STAFF), Ok(()));
        let counting = snapshot(&app);
        assert_eq!(counting["state"], "setup");
        assert_eq!(counting["start_lights"]["red"], 1);
        assert_eq!(app.sim.drive(), Some(Drive::Countdown));
        assert!(app.is_live());
        // Anyone's chaos calls the countdown off.
        assert_eq!(app.handle(r#"{"type":"chaos"}"#, None), Ok(()));
        assert!(!app.is_live());
        assert_eq!(snapshot(&app)["start_lights"], Value::Null);
    }

    #[test]
    fn the_start_lights_show_on_the_controller_lamps() {
        let folder = tempfile::tempdir().unwrap();
        for kind in ["races", "tracks"] {
            std::fs::create_dir(folder.path().join(kind)).unwrap();
        }
        std::fs::write(
            folder.path().join("races/lights.json"),
            r#"{"format": "slotpilot.race", "version": 1, "name": "Lights",
                "mode": {"kind": "laps", "laps": 10}, "finish": "each_driver",
                "pause": {"running_lap": "continue", "race_clock": "runs"},
                "start_lights": {}}"#,
        )
        .unwrap();
        std::fs::write(
            folder.path().join("tracks/lamps.json"),
            r##"{"format": "slotpilot.track", "version": 2, "name": "Lamps",
                "grid": "past_line",
                "devices": [{"id": "sim", "name": "Simulator", "main": true,
                             "connection": {"kind": "simulator"},
                             "start_lights": [{"kind": "outputs",
                                               "red": [{"output": 1, "on": "high"}]}]}],
                "lanes": [{"color": "#3b82f6", "min_lap_s": 0.05}]}"##,
        )
        .unwrap();
        let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
        let (app, _events) = app_on(&folder, db);
        assert_eq!(app.sim.lights(), Lights::default());
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(app.sim.lights(), Lights::f1(1, false, false));
        // Chaos calls the countdown off: the lamps go out.
        app.handle(r#"{"type":"chaos"}"#, None).unwrap();
        assert_eq!(app.sim.lights(), Lights::default());
    }

    #[test]
    fn refused_commands_report_not_allowed() {
        let (app, _events, _folder) = app();
        assert_eq!(
            app.handle(r#"{"type":"pause"}"#, STAFF),
            Err(ErrorCode::NotAllowed)
        );
    }

    #[test]
    fn unreadable_messages_report_bad_message() {
        let (app, _events, _folder) = app();
        assert_eq!(app.handle("not json", STAFF), Err(ErrorCode::BadMessage));
        assert_eq!(
            app.handle(r#"{"type":"fly"}"#, STAFF),
            Err(ErrorCode::BadMessage)
        );
    }

    #[test]
    fn simulated_passes_go_to_the_simulator() {
        let (app, events, _folder) = app();
        assert_eq!(app.handle(r#"{"type":"sim_pass","lane":1}"#, STAFF), Ok(()));
        assert!(matches!(
            events.try_recv(),
            Ok(TrackEvent::Pass { lane: 1, .. })
        ));
        assert_eq!(
            app.handle(r#"{"type":"sim_pass","lane":8}"#, STAFF),
            Err(ErrorCode::UnknownLane)
        );
        assert_eq!(
            app.handle(r#"{"type":"sim_leave","lane":1}"#, STAFF),
            Ok(())
        );
        assert!(matches!(
            events.try_recv(),
            Ok(TrackEvent::Leave { lane: 1, .. })
        ));
        assert_eq!(
            app.handle(r#"{"type":"sim_leave","lane":0}"#, None),
            Err(ErrorCode::Unauthorized)
        );
        assert_eq!(
            app.handle(r#"{"type":"sim_refuel_enter","lane":1}"#, STAFF),
            Ok(())
        );
        assert!(matches!(
            events.try_recv(),
            Ok(TrackEvent::RefuelEnter { lane: 1, .. })
        ));
        assert_eq!(
            app.handle(r#"{"type":"sim_refuel_exit","lane":1}"#, STAFF),
            Ok(())
        );
        assert!(matches!(
            events.try_recv(),
            Ok(TrackEvent::RefuelExit { lane: 1, .. })
        ));
        assert_eq!(
            app.handle(r#"{"type":"sim_refuel_enter","lane":0}"#, None),
            Err(ErrorCode::Unauthorized)
        );
    }

    #[test]
    fn profiles_are_chosen_by_message_and_published() {
        let (app, _events, _folder) = app();
        let mut updates = app.subscribe();
        assert_eq!(
            app.handle(r#"{"type":"select_race","id":"time-5min"}"#, STAFF),
            Ok(())
        );
        assert_eq!(snapshot(&app)["race_profile"]["id"], "time-5min");
        assert!(updates.try_recv().is_ok());
        assert_eq!(
            app.handle(r#"{"type":"select_track","id":"nope"}"#, STAFF),
            Err(ErrorCode::UnknownProfile)
        );
    }

    #[test]
    fn reloading_reads_the_profile_files_again() {
        let (app, _events, folder) = app();
        let mut extra = slotpilot_store::RaceProfile::from_json(
            "x",
            &fs::read_to_string(folder.path().join("races/laps-10.json")).unwrap(),
        )
        .unwrap();
        extra.name = "3 laps".into();
        extra.rules.mode = slotpilot_core::RaceMode::Laps(3);
        fs::write(folder.path().join("races/laps-3.json"), extra.to_json()).unwrap();
        fs::write(folder.path().join("races/broken.json"), "{").unwrap();

        assert_eq!(app.handle(r#"{"type":"reload_profiles"}"#, STAFF), Ok(()));
        let races = status(&app)["profiles"]["races"].clone();
        assert!(
            races
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["id"] == "laps-3")
        );
    }

    fn rename_race(app: &App, id: &str, name: &str) -> Chosen {
        app.change_profiles(|dir, chosen| {
            let mut profile = dir.load().races.into_iter().find(|r| r.id == id).unwrap();
            profile.name = name.into();
            dir.update_race(&profile).map(|_| chosen.clone())
        })
        .unwrap()
    }

    fn race_names(app: &App) -> Vec<String> {
        status(app)["profiles"]["races"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["name"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn changed_profiles_reach_the_browsers_at_once_in_setup() {
        let (app, _events, _folder) = app();
        let mut updates = app.subscribe();
        let chosen = rename_race(&app, "laps-10", "Ten laps");
        assert_eq!(
            chosen,
            Chosen {
                track: "standard".into(),
                race: "laps-10".into()
            }
        );
        assert!(updates.try_recv().is_ok());
        assert!(race_names(&app).contains(&"Ten laps".to_owned()));
        assert_eq!(snapshot(&app)["race_profile"]["name"], "Ten laps");
    }

    #[test]
    fn profiles_changed_during_a_race_apply_back_in_setup() {
        let (app, _events, _folder) = app();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        rename_race(&app, "laps-10", "Ten laps");
        assert_eq!(snapshot(&app)["race_profile"]["name"], "10 laps");
        assert!(!race_names(&app).contains(&"Ten laps".to_owned()));
        app.handle(r#"{"type":"pause"}"#, STAFF).unwrap();
        assert!(!race_names(&app).contains(&"Ten laps".to_owned()));

        app.handle(r#"{"type":"discard"}"#, STAFF).unwrap();
        assert!(race_names(&app).contains(&"Ten laps".to_owned()));
        assert_eq!(snapshot(&app)["race_profile"]["name"], "Ten laps");
    }

    #[test]
    fn failed_profile_changes_change_nothing() {
        let (app, _events, _folder) = app();
        let mut updates = app.subscribe();
        let result: Result<(), &str> = app.change_profiles(|_, _| Err("refused"));
        assert_eq!(result, Err("refused"));
        assert!(updates.try_recv().is_err());
    }

    #[test]
    fn reloading_during_a_race_is_refused() {
        let (app, _events, _folder) = app();
        app.handle(r#"{"type":"start"}"#, STAFF).unwrap();
        assert_eq!(
            app.handle(r#"{"type":"reload_profiles"}"#, STAFF),
            Err(ErrorCode::NotAllowed)
        );
    }

    #[test]
    fn changes_need_a_login_with_race_control_or_admin() {
        let (app, events, _folder) = app();
        let changes = [
            r#"{"type":"start"}"#,
            r#"{"type":"sim_pass","lane":0}"#,
            r#"{"type":"select_race","id":"time-5min"}"#,
            r#"{"type":"select_track","id":"x"}"#,
            r#"{"type":"reload_profiles"}"#,
        ];
        for change in changes {
            assert_eq!(app.handle(change, None), Err(ErrorCode::Unauthorized));
        }
        assert_eq!(snapshot(&app)["state"], "setup");
        assert_eq!(snapshot(&app)["race_profile"]["id"], "laps-10");
        assert!(events.try_recv().is_err());

        assert_eq!(app.handle(r#"{"type":"start"}"#, Some(Role::Admin)), Ok(()));
        assert_eq!(app.handle(r#"{"type":"pause"}"#, STAFF), Ok(()));
    }

    #[test]
    fn unreadable_messages_are_reported_before_the_login_is_checked() {
        let (app, _events, _folder) = app();
        assert_eq!(app.handle("not json", None), Err(ErrorCode::BadMessage));
    }

    #[test]
    fn errors_are_written_as_json() {
        let error: Value = serde_json::from_str(&error_json(ErrorCode::UnknownLane)).unwrap();
        assert_eq!(error, json!({"type": "error", "code": "unknown_lane"}));
    }

    /// One message of each kind the WebSocket and `POST /api/commands`
    /// take.
    fn one_of_each_command() -> Vec<Value> {
        vec![
            json!({"type": "start"}),
            json!({"type": "name_next_run", "name": "Club race"}),
            json!({"type": "pause"}),
            json!({"type": "resume"}),
            json!({"type": "chaos"}),
            json!({"type": "end"}),
            json!({"type": "end_run"}),
            json!({"type": "discard_heat"}),
            json!({"type": "back_to_setup"}),
            json!({"type": "select_kind", "kind": "race"}),
            json!({"type": "set_mini", "mini": {"length": {"kind": "laps", "laps": 5}}}),
            json!({"type": "discard"}),
            json!({"type": "restart"}),
            json!({"type": "recover_run"}),
            json!({"type": "discard_recovery"}),
            json!({"type": "sim_pass", "lane": 0}),
            json!({"type": "sim_leave", "lane": 0}),
            json!({"type": "sim_refuel_enter", "lane": 0}),
            json!({"type": "sim_refuel_exit", "lane": 0}),
            json!({"type": "sim_sector", "lane": 0}),
            json!({"type": "sim_chaos"}),
            json!({"type": "probe_ack", "id": 1, "display": "tv"}),
            json!({"type": "select_track", "id": "x"}),
            json!({"type": "select_race", "id": "x"}),
            json!({"type": "reload_profiles"}),
            json!({"type": "assign_lane", "lane": 0, "driver": null, "car": null}),
            json!({"type": "change_driver", "lane": 0, "driver": 1}),
            json!({"type": "weather", "rain": true}),
            json!({"type": "set_entrants", "entrants": []}),
            json!({"type": "set_start_order", "order": "manual"}),
            json!({"type": "draw_start_order"}),
            json!({"type": "give_penalty", "lane": 0, "penalty": {"kind": "stop_and_go"}}),
            json!({"type": "revoke_penalty", "id": 0}),
            json!({"type": "correct", "lane": 0, "correction": {"kind": "adjust_laps", "laps": 1}}),
            json!({"type": "revoke_correction", "id": 0}),
            json!({"type": "replay_start", "result": 1}),
            json!({"type": "replay_control", "speed": 2, "paused": false, "at_ms": 0}),
            json!({"type": "replay_stop"}),
        ]
    }

    /// Each command of the API specification's `Command` says the role
    /// `required_role` asks for.
    #[test]
    fn every_command_says_the_role_it_needs() {
        let spec = crate::openapi::specification();
        let described: std::collections::BTreeMap<String, String> =
            spec["components"]["schemas"]["Command"]["oneOf"]
                .as_array()
                .unwrap()
                .iter()
                .map(|variant| {
                    (
                        variant["properties"]["type"]["enum"][0]
                            .as_str()
                            .unwrap()
                            .to_owned(),
                        variant["description"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned(),
                    )
                })
                .collect();
        let samples = one_of_each_command();
        let sampled: std::collections::BTreeSet<String> = samples
            .iter()
            .map(|sample| sample["type"].as_str().unwrap().to_owned())
            .collect();
        assert!(
            described.keys().eq(sampled.iter()),
            "add one of each command to one_of_each_command"
        );
        for sample in samples {
            crate::openapi::assert_matches(
                json!({"$ref": "#/components/schemas/Command"}),
                &sample,
            );
            let kind = sample["type"].as_str().unwrap().to_owned();
            let message: ClientMessage = serde_json::from_value(sample).unwrap();
            let role = match required_role(&message) {
                None => "Role: none.",
                Some(Role::RaceControl) => "Role: race control.",
                Some(Role::Admin) => "Role: administrator.",
            };
            assert!(
                described[&kind].ends_with(role),
                "{kind}: end its comment with \"{role}\": {}",
                described[&kind]
            );
        }
    }
}
