//! What changes rarely ([`Status`]): the speech output, the look and the
//! sign-ups.

use super::*;

/// What changes rarely, as the message `status`: sent to every client on
/// connecting, whenever something in it changes, and again to a client
/// that missed messages.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Status {
    /// Whether race control should hear of the automatic backups: the
    /// last one failed, or the last that worked is over a week old.
    #[schema(required = true)]
    pub backup: Option<slotpilot_store::BackupNotice>,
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

/// The speech output of every display: who speaks, the race events none
/// speaks, and the voice of the service for each language (a language
/// left out has the default voice). Signal tones do not depend on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = Speech)]
pub struct SpeechDto {
    pub output: SpeechOutput,
    pub muted: Vec<String>,
    /// The race events spoken in their short form, without times,
    /// positions or numbers.
    pub short: Vec<String>,
    /// Whether race control sends the announcements to prepare ahead.
    pub prepare: bool,
    pub voices: BTreeMap<String, String>,
}
