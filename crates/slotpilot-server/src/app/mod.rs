//! Shared service state: the session, the simulator, the link to the
//! track controller and the channel that carries snapshots to every
//! connected browser.
//!
//! This file holds [`App`] and the few methods everything needs; the
//! other methods live in the submodules by topic.

use std::collections::VecDeque;
use std::fs;
use std::io::{Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use slotpilot_cc::{Controller, Drive, Lanes, Lights, TrackEvent};
use slotpilot_cc_adalight::Lamp;
use slotpilot_cc_sim::{SIMULATOR_LANES, SimError, Simulator};
use slotpilot_core::LockExt;
use slotpilot_store::lap_log::LapBatch;
use slotpilot_store::uuids::Uuid;
use slotpilot_store::{
    Appearance, AtomicFile, BACKUPS_FOLDER, BackupError, BackupNotice, CarId, CommandAction,
    CommandButton, CommandGiver, Content, Database, DatabaseCopy, DevicePin, DriverId, Extensions,
    LoggedCommand, OnFailure, ProfileDir, Profiles, ResultKind, Role, SAFETY_BACKUP_PREFIX,
    SharedTracks, SpeechSettings, StagedRestore, StartRefusal, TeamId, checked_run_name, db,
    utc_timestamp,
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
use crate::profile_api::{foreign_track_logo_url, track_logo_url};
use crate::protocol::{
    AppearanceNotice, CarRef, ClientMessage, ControllerError, DeviceClock, DeviceDto, DeviceState,
    EntrantInput, ErrorCode, LampDto, PodiumSeriesDto, ProfileRef, RaceStatus, ReplayScope,
    ServerMessage, SignupNotice, Snapshot, SpeechDto, Status,
};
use crate::replay::{Known, KnownLane, Replay, ReplayChange, ReplayPlayer, people_of};
use crate::roster::{EntrantError, Roster};
use crate::sample;
use crate::session::{
    ButtonPress, Command, ResultChange, Session, SessionError, SetupChoices, UnsavedLaps,
    heat_index,
};
use crate::speech_engine::Voice;

mod backup;
mod commands;
mod data_import;
mod devices;
mod diagnostics;
mod entrants;
mod events;
mod journal;
mod lap_log;
mod profiles;
mod publish;
mod replay;
mod results;
mod settings;

pub use self::backup::RestoreError;
pub use self::data_import::{ImportFailure, ImportProgress};
pub use self::diagnostics::{
    DeviceDiagnosticsDto, Diagnostics, IoDto, KnownPinsDto, LampTestError, PinNameDto,
    PowerTestError,
};
#[cfg(test)]
pub(crate) use self::lap_log::is_replaced;
pub use self::profiles::{Chosen, report_problems};
pub(crate) use self::publish::to_json;
pub use self::publish::{Feed, error_json, heartbeat_json};

use self::devices::wanted_drive;
use self::lap_log::LapsWaiting;

#[derive(Clone)]
pub struct App {
    session: Arc<Mutex<Session>>,
    /// Held through a whole [`publish`](Self::publish), and while a new
    /// browser's first status and snapshot are made, so the journal, the
    /// results and the messages to the browsers follow the session's
    /// changes in the order they happened. Taken before every other lock,
    /// never while holding one.
    pub(crate) publishing: Arc<Mutex<()>>,
    sim: Simulator,
    /// Which devices of the track are wanted and how their connections
    /// stand.
    links: Links,
    profile_dir: Arc<ProfileDir>,
    roster: Roster,
    /// The track profiles as they are now, to find the one a saved result
    /// belongs to.
    own_tracks: SharedTracks,
    updates: broadcast::Sender<String>,
    /// Whether profile files changed while something ran; the session gets
    /// them at the next return to setup.
    profiles_changed: Arc<AtomicBool>,
    /// A firmware update of the OSRP device runs: nothing starts meanwhile.
    firmware_updating: Arc<AtomicBool>,
    /// How far the data import under way is.
    import_progress: Arc<ImportProgress>,
    /// When the race clock was last written to the journal.
    clock_written: Arc<Mutex<Option<Instant>>>,
    /// The journal changes a failed write left, written first the next
    /// time.
    journal_backlog: Arc<Mutex<JournalBacklog>>,
    /// Laps not written to the lap log yet.
    laps_waiting: Arc<Mutex<Vec<LapsWaiting>>>,
    /// The lap log could not be written, as the status tells race control.
    lap_log_failing: Arc<AtomicBool>,
    /// When the page for testing the track was last in use.
    track_tested: Arc<Mutex<Option<Instant>>>,
    /// The setup choices last written to the database.
    choices_written: Arc<Mutex<Option<SetupChoices>>>,
    /// The track power last switched, per lane.
    power_switched: Arc<Mutex<Option<Vec<bool>>>>,
    /// What the controller was last told of the cars.
    drive_switched: Arc<Mutex<Option<Drive>>>,
    /// The mask sent to the track's Control Unit: the cars whose passes it
    /// ignores; `None` until one was sent to the one connected.
    mask_switched: Arc<Mutex<Option<u8>>>,
    /// The starts begun that the track's Control Unit reset its timer for.
    timer_reset_for: Arc<Mutex<u64>>,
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
    /// The voices that can speak, as last read: the status goes out too
    /// often to look for them each time.
    voices: Arc<Mutex<Vec<Voice>>>,
    /// Reads them. Held meanwhile, so what is kept is what was read last.
    read_voices: Arc<Mutex<Option<ReadVoices>>>,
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
    /// The revision of the drivers, teams and cars, as the status tells
    /// race control's setup ([`App::roster_changed`]).
    roster_revision: Arc<AtomicU64>,
    /// The log of each plugin (`plugin_log.rs`).
    plugin_logs: PluginLogs,
    /// The series table last worked out for the winner screen: of which
    /// run, at which results stamp.
    podium_series: Arc<Mutex<Option<KeptSeries>>>,
    /// The track record last read from the saved results.
    saved_record: Arc<Mutex<Option<KeptRecord>>>,
    /// The race evening open, if any, and its section set up last.
    pub(crate) evening: Arc<Mutex<crate::evening::EveningRuntime>>,
    /// The replay race control plays on every display, if any.
    replay: Arc<Mutex<Option<ReplayPlayer>>>,
}

/// Gives the voices that can speak now.
type ReadVoices = Box<dyn Fn() -> Vec<Voice> + Send + Sync>;

/// A series table for the winner screen: the run, the results stamp it
/// was worked out at, and the table (none if the run counts for no
/// series).
type KeptSeries = (String, u64, Option<PodiumSeriesDto>);

/// The fastest lap saved on a track profile: the track's id, the results
/// stamp it was read at, and the lap in ms (none without a lap saved).
type KeptRecord = (String, u64, Option<u64>);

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
            own_tracks: SharedTracks::default(),
            updates,
            profiles_changed: Arc::default(),
            firmware_updating: Arc::default(),
            import_progress: Arc::default(),
            clock_written: Arc::default(),
            journal_backlog: Arc::default(),
            laps_waiting: Arc::default(),
            lap_log_failing: Arc::default(),
            track_tested: Arc::default(),
            choices_written: Arc::default(),
            power_switched: Arc::default(),
            drive_switched: Arc::default(),
            mask_switched: Arc::default(),
            timer_reset_for: Arc::default(),
            latency: Arc::default(),
            sim_points: Arc::new(Mutex::new(vec![0; SIMULATOR_LANES])),
            lights_switched: Arc::default(),
            power_test: Arc::default(),
            speech: Arc::default(),
            voices: Arc::default(),
            read_voices: Arc::default(),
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
            roster_revision: Arc::new(AtomicU64::new(first_revision(SystemTime::now()))),
            plugin_logs: PluginLogs::default(),
            podium_series: Arc::default(),
            saved_record: Arc::default(),
            evening: Arc::default(),
            replay: Arc::default(),
        };
        app.read_own_tracks(&app.profile_dir.load());
        app.note_profiles();
        app.read_track_logos(&mut app.session());
        app.load_speech_settings();
        app.load_free_driving();
        app.load_appearance();
        app.restore_choices();
        app.refresh_field();
        app.find_interrupted_run();
        app.discard_unfinished_laps();
        app.load_evening();
        app
    }

    pub(crate) fn session(&self) -> MutexGuard<'_, Session> {
        // A panic while holding the lock leaves the session usable; keep going.
        self.session.lock_or_recover()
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
}

#[cfg(test)]
pub(crate) mod tests;
