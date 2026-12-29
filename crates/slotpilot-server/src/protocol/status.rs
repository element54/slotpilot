//! What changes rarely ([`Status`]): the speech output, the look and the
//! sign-ups.

use slotpilot_store::speech_entries::former_output;
use slotpilot_store::{SpeechEntryKind, SpeechSettings};

use super::*;
use crate::speech_engine::Voice;
use crate::speech_voices::speaks;

/// What changes rarely, as the message `status`: sent to every client on
/// connecting, whenever something in it changes, and again to a client
/// that missed messages.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Status {
    /// Whether race control should hear of the automatic backups: the
    /// last one failed, or the last that worked is over a week old.
    #[schema(required = true)]
    pub backup: Option<slotpilot_store::BackupNotice>,
    /// The last laps could not be written to the lap log; tried again until
    /// it works. The run and its results go on without it.
    pub lap_log_failing: bool,
    /// What the displays speak, as administrators set it.
    pub speech: SpeechDto,
    /// The devices of the chosen track profile, in its order, and how the
    /// connection to each stands.
    pub devices: Vec<DeviceDto>,
    /// A run interrupted by a crash of the service, found on its start;
    /// race control continues it (paused) or discards it.
    #[schema(required = true)]
    pub recovery: Option<RecoveryDto>,
    /// How a mini race is set up, kept while other kinds are chosen.
    pub mini: MiniRace,
    /// The length of the chosen kind that race control may change in
    /// setup (`set_length`), and whether it did; `null` for a mini race,
    /// a knock-out race of one run and practice that ends freely.
    #[schema(required = true)]
    pub setup_length: Option<SetupLengthDto>,
    /// The field: who drives, one list for practice, qualifying and races,
    /// in race control's order, with their cars and lanes. A race in heats
    /// drives it in its start order (the snapshot's `meeting.entrants`).
    /// Kept when the kind, the profiles or the track change.
    pub field: Vec<FieldEntryDto>,
    /// The penalty catalog and stop-and-go rules of what is chosen: the
    /// race profile, or a mini race's defaults.
    pub penalty_rules: PenaltyRulesDto,
    /// The profiles to choose from in setup.
    pub profiles: ProfileLists,
    /// Guests signing themselves up: whether the desk is open and how
    /// many sign-ups wait for race control.
    pub signups: SignupNotice,
    /// The theme chosen per area, and the revision of the look: every
    /// page loads `GET /api/appearance` again when it changes.
    pub appearance: AppearanceNotice,
    /// The revision of the race views of packages: every display loads
    /// `GET /api/views` again when it changes. It changes whenever they
    /// change through the service: a layout made, changed, switched on or
    /// off, a package uploaded or deleted, a backup restored. It starts
    /// anew at each start of the service, so compare it for being
    /// different, not larger.
    pub views_revision: u64,
    /// The revision of the presets of race views: every page with the menu
    /// loads `GET /api/presets` again when it changes, for the presets
    /// shown there. It changes whenever a preset is made, changed or
    /// deleted, and when a backup is restored. It starts anew at each
    /// start of the service, so compare it for being different, not
    /// larger.
    pub presets_revision: u64,
    /// The revision of the drivers, teams and cars: race control's setup
    /// loads `GET /api/drivers`, `/api/teams` and `/api/cars` again when it
    /// changes, e.g. for a guest entered in another browser. It changes
    /// whenever one of them is made, changed or deleted, and when a backup
    /// is restored. It starts anew at each start of the service, so compare
    /// it for being different, not larger.
    pub roster_revision: u64,
    /// On a track whose main device is a Carrera Control Unit, how the run
    /// under way keeps its fuel (else how the next would); `null` on any
    /// other track.
    #[schema(required = true)]
    pub control_unit: Option<ControlUnitRunDto>,
}

/// The length of the chosen kind in setup: the race's laps or duration,
/// practice's time limit or qualifying's laps or duration.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, ToSchema)]
#[schema(as = SetupLength)]
pub struct SetupLengthDto {
    /// The kind it is of, as `set_length` takes it.
    pub kind: SessionKind,
    /// The race profile's own length.
    pub profile: RunLength,
    /// What race control set in place of it, of the same kind (laps or
    /// time); `null`: the profile's. It holds until another race profile
    /// is chosen, and every run of the kind begun meanwhile is driven by
    /// it; the race profile itself stays as it is.
    #[schema(required = true)]
    pub changed: Option<RunLength>,
}

/// How a run on a Carrera Control Unit keeps its fuel: taken from the
/// Control Unit's fuel mode switch and pit lane adapter when it begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ControlUnitRun)]
pub struct ControlUnitRunDto {
    /// Where the fuel comes from: `control_unit` (its switch on ON or
    /// REAL; the race profile's fuel is off) or `race_profile` (on OFF).
    pub fuel: FuelSourceDto,
    /// Whether the cars stop in the Control Unit's pit lane (its adapter
    /// connected), which counts their pit stops and is where they refuel.
    pub pit_lane: bool,
    /// The switch or the adapter changed during the run under way, which
    /// keeps how it began until it ends.
    pub changed: bool,
}

/// Where the fuel of a run comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = FuelSource)]
pub enum FuelSourceDto {
    /// The Control Unit keeps the cars' fuel.
    ControlUnit,
    /// The race profile's fuel, simulated by the service.
    RaceProfile,
}

/// The theme chosen per area, as the status tells every page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct AppearanceNotice {
    /// The id of the theme chosen for the race views and what covers
    /// them; `null`: the standard. As chosen: whether the theme is there
    /// and usable, `GET /api/appearance` says.
    #[schema(required = true)]
    pub display: Option<String>,
    /// The id of the theme chosen for every other page; `null`: the
    /// standard.
    #[schema(required = true)]
    pub interface: Option<String>,
    /// Changes whenever the look changes through the service: a theme
    /// chosen, uploaded, changed or deleted, a backup restored. It starts
    /// anew at each start of the service, so compare it for being
    /// different, not larger.
    pub revision: u64,
}

/// Guests signing themselves up, as race control's notice shows it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct SignupNotice {
    /// Whether guests may sign up now.
    pub open: bool,
    /// How many sign-ups wait to be accepted, merged or rejected.
    pub pending: usize,
    /// Changes whenever what the sign-up's QR codes carry changes (an
    /// opening with a new key, the Wi-Fi, the closing), so displays read
    /// them again (`GET /api/signup/codes`); only compared, never counted.
    pub revision: u64,
}

/// The speech output of every display: who speaks, and the race events none
/// speaks. Signal tones do not depend on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Speech)]
pub struct SpeechDto {
    /// Whether announcements are spoken at all.
    pub speak: bool,
    /// Who speaks them, in the order of preference, only those switched on:
    /// a display takes the first that can speak its language, and the next
    /// one if that fails or takes too long.
    pub entries: Vec<SpeechEntryNotice>,
    /// After how many seconds the next entry speaks instead.
    #[schema(minimum = 1, maximum = 15)]
    pub fallback_after_s: u32,
    pub muted: Vec<String>,
    /// The race events spoken in their short form, without times,
    /// positions or numbers.
    pub short: Vec<String>,
    /// Whether race control sends the announcements to prepare ahead.
    pub prepare: bool,
    /// What comes closest to `speak` and `entries` in the terms of earlier
    /// versions, for pages still open from them.
    #[schema(deprecated)]
    pub output: SpeechOutput,
    /// Always empty, for the same pages: without a voice they get the first
    /// entry of the service that speaks.
    #[schema(deprecated)]
    pub voices: BTreeMap<String, String>,
}

/// One of those who may speak the announcements, without the voice: that is
/// the service's affair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct SpeechEntryNotice {
    /// Names the entry in `GET /api/speech` (`entry`).
    pub id: String,
    pub kind: SpeechKind,
    /// The only language it speaks; `null`: every one it can.
    #[schema(required = true)]
    pub language: Option<String>,
    /// The languages it has a voice for now, by their codes, without those
    /// that an entry before it speaks with the very same voice; a display need
    /// not ask it for another of the languages displays have. `null` for the
    /// browser: only the display knows.
    #[schema(required = true)]
    pub speaks: Option<Vec<String>>,
}

/// What speaks: Piper or eSpeak NG of the service, or the display's
/// browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SpeechKind {
    Piper,
    EspeakNg,
    Browser,
}

impl SpeechDto {
    /// `settings` as the displays need them, with the `voices` that can speak
    /// now.
    pub fn new(settings: &SpeechSettings, voices: &[Voice]) -> Self {
        let entries = settings.entries.iter().filter(|entry| entry.on);
        SpeechDto {
            speak: settings.speak,
            entries: entries
                .map(|entry| SpeechEntryNotice {
                    id: entry.id.clone(),
                    kind: match entry.kind {
                        SpeechEntryKind::Piper { .. } => SpeechKind::Piper,
                        SpeechEntryKind::EspeakNg => SpeechKind::EspeakNg,
                        SpeechEntryKind::Browser => SpeechKind::Browser,
                    },
                    language: entry.language.clone(),
                    speaks: speaks(entry, &settings.entries, voices),
                })
                .collect(),
            fallback_after_s: settings.fallback_after_s,
            muted: settings.muted.iter().cloned().collect(),
            short: settings.short.iter().cloned().collect(),
            prepare: settings.prepare,
            output: former_output(settings.speak, &settings.entries),
            voices: BTreeMap::new(),
        }
    }
}
