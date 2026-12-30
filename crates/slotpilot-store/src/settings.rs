//! Service settings stored in the database, each with a default.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use slotpilot_core::DEFAULT_OUTLIER_PERCENT;

use crate::certificates::CertificateChoice;
use crate::db::{Database, DbError};
use crate::extensions::{STANDARD_THEME, is_part_id, is_valid_id};
use crate::speech_entries::{
    DEFAULT_FALLBACK_AFTER_S, FALLBACK_AFTER_S, SpeechEntry, default_entries, from_former,
};

/// How long a login lasts unless set otherwise: 12 hours.
pub const DEFAULT_SESSION_LIFETIME: Duration = Duration::from_secs(12 * 60 * 60);

const SESSION_LIFETIME_KEY: &str = "session_lifetime_s";
const SETUP_CHOICES_KEY: &str = "setup_choices";
const BROWSER_START_KEY: &str = "browser_start";
const OPEN_RACE_CONTROL_KEY: &str = "open_race_control";
const DISPLAY_ADDRESS_KEY: &str = "display_address";
const SPEECH_KEY: &str = "speech";
const CORS_ORIGINS_KEY: &str = "cors_origins";
const CERTIFICATE_DESIGN_KEY: &str = "certificate_design";
const COMMAND_LOG_DAYS_KEY: &str = "command_log_days";
const FIRMWARE_UPDATE_KEY: &str = "firmware_update";
const FREE_DRIVING_KEY: &str = "count_free_driving";
const OUTLIER_PERCENT_KEY: &str = "consistency_outlier_percent";
const APPEARANCE_KEY: &str = "appearance";

/// The thresholds an administrator may set for the consistency rating's
/// outliers: laps this many percent slower than the median are left out.
pub const OUTLIER_PERCENTS: std::ops::RangeInclusive<u32> = 1..=1000;

/// Who speaks the announcements of the displays, as one choice: what the
/// settings held up to 0.3.0, before the table of speech entries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum SpeechOutput {
    /// The service (Piper or eSpeak NG) if it can speak the display's
    /// language, else the browser.
    #[default]
    Auto,
    /// Only the service.
    Server,
    /// Only the browser, with its own voices (which may be online ones).
    Browser,
    /// No display speaks.
    Off,
}

/// The speech output for every display, as administrators set it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechSettings {
    /// Whether announcements are spoken at all; signal tones do not depend
    /// on it.
    pub speak: bool,
    /// Who speaks them: a display takes the first entry that can.
    pub entries: Vec<SpeechEntry>,
    /// How long an entry may take before the next one speaks, in seconds
    /// ([`FALLBACK_AFTER_S`]).
    pub fallback_after_s: u32,
    /// The kinds of race event no display speaks, e.g. `fastest_lap`.
    pub muted: BTreeSet<String>,
    /// The kinds of race event spoken in their short form: the drivers'
    /// names but no times, positions or numbers.
    pub short: BTreeSet<String>,
    /// Whether announcements without times are prepared ahead for the
    /// drivers on the track.
    pub prepare: bool,
    /// How Piper is told to pronounce words it reads wrong: by language
    /// code, each word or phrase with how to write it so that it sounds
    /// right, e.g. `Chaos` as `Kaos`. Whole words, in any case; the texts
    /// shown stay as they are.
    pub pronunciations: BTreeMap<String, BTreeMap<String, String>>,
}

impl Default for SpeechSettings {
    fn default() -> Self {
        SpeechSettings {
            speak: true,
            entries: default_entries(),
            fallback_after_s: DEFAULT_FALLBACK_AFTER_S,
            muted: BTreeSet::new(),
            short: BTreeSet::new(),
            prepare: true,
            pronunciations: default_pronunciations(),
        }
    }
}

/// The words of the announcements that Piper's German voices read wrong,
/// found by the phonemes eSpeak NG makes of them, which every one of these
/// voices speaks: "Chaos" with "sch", "Bestzeit" as "be-stzeit".
fn default_pronunciations() -> BTreeMap<String, BTreeMap<String, String>> {
    let german = [
        ("Bestzeit", "Best-Zeit"),
        ("Chaos", "Kaos"),
        ("Pole", "Pohl"),
        ("Qualifying", "Quollifaiing"),
        ("Stop and Go", "Stopp änd Go"),
    ];
    let words = german.map(|(word, spoken)| (word.to_owned(), spoken.to_owned()));
    [("de".to_owned(), words.into())].into()
}

/// The speech settings `stored`, each field missing taken from the
/// defaults; `None` if they cannot be read.
///
/// Up to 0.3.0 they had `output` and `voices` in place of the table: they
/// are read as the table that speaks as they did ([`from_former`]) and
/// written as such the next time the settings are saved.
fn read_speech_settings(stored: serde_json::Value) -> Option<SpeechSettings> {
    use serde_json::{Value, from_value, json, to_value};
    let Value::Object(mut stored) = stored else {
        return None;
    };
    let entries = if let Some(Value::Array(entries)) = stored.remove("entries") {
        entries.into_iter().filter_map(read_entry).collect()
    } else {
        let mut former = |field| stored.remove(field).unwrap_or_default();
        let output = from_value(former("output")).unwrap_or_default();
        let voices = from_value(former("voices")).unwrap_or_default();
        let (speak, entries) = from_former(output, &voices);
        stored.entry("speak").or_insert(json!(speak));
        entries
    };
    stored.insert("entries".to_owned(), to_value(entries).ok()?);
    if let Some(seconds) = stored.remove("fallback_after_s")
        && let Ok(seconds) = from_value::<u32>(seconds)
    {
        let seconds = seconds.clamp(*FALLBACK_AFTER_S.start(), *FALLBACK_AFTER_S.end());
        stored.insert("fallback_after_s".to_owned(), json!(seconds));
    }
    let mut settings = to_value(SpeechSettings::default()).ok()?;
    settings.as_object_mut()?.extend(stored);
    from_value(settings).ok()
}

/// An entry as stored; left out if it cannot be read, e.g. one of a kind
/// that only a later version knows, so the others stay.
fn read_entry(stored: serde_json::Value) -> Option<SpeechEntry> {
    let id = stored["id"].as_str().unwrap_or("without an id").to_owned();
    serde_json::from_value(stored)
        .inspect_err(|error| tracing::warn!("speech entry {id} left out: {error}"))
        .ok()
}

/// The theme chosen for each area of the UI, by its id; `None` is the
/// standard, the look the UI has without a theme.
///
/// Kept as JSON (`{"display": "slotpilot-neon", "interface": null}`).
/// Whether a theme of that id exists, and has no problem, is not checked
/// here: an area whose theme is missing or broken looks standard too.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(default)]
pub struct Appearance {
    /// The theme of the race views and what covers them.
    pub display: Option<String>,
    /// The theme of every other page.
    pub interface: Option<String>,
}

impl Appearance {
    /// `stored` as kept in the database; the standard in both areas if it
    /// cannot be read, and in an area left out or given an id no theme can
    /// have (`standard` included, which names the standard itself).
    fn from_setting(stored: &str) -> Self {
        let theme = |id: Option<String>| {
            id.filter(|id| (is_valid_id(id) || is_part_id(id)) && id != STANDARD_THEME)
        };
        let stored: Appearance = serde_json::from_str(stored).unwrap_or_default();
        Appearance {
            display: theme(stored.display),
            interface: theme(stored.interface),
        }
    }
}

/// A page the service opens in a browser on the machine it runs on, once
/// it has started.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BrowserTarget {
    /// The start page: race control.
    Home,
    /// A preset of a race view, by its slug.
    Preset(String),
}

impl BrowserTarget {
    /// As kept in the database: `home` or `preset:<slug>`.
    fn to_setting(&self) -> String {
        match self {
            BrowserTarget::Home => "home".to_owned(),
            BrowserTarget::Preset(slug) => format!("preset:{slug}"),
        }
    }

    /// A target as kept in the database, if it is one.
    fn from_setting(value: &str) -> Option<Self> {
        match value.split_once(':') {
            Some(("preset", slug)) if !slug.is_empty() => {
                Some(BrowserTarget::Preset(slug.to_owned()))
            }
            _ if value == "home" => Some(BrowserTarget::Home),
            _ => None,
        }
    }
}

/// What the service opens in a browser on the machine it runs on, once it
/// has started: every target once, in this order; none opens nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserStart {
    targets: Vec<BrowserTarget>,
}

impl Default for BrowserStart {
    /// The start page, also for a service that never stored a choice.
    fn default() -> Self {
        BrowserStart::new([BrowserTarget::Home])
    }
}

impl BrowserStart {
    /// Opens `targets` in their order, each once (a repeated one is left
    /// out).
    pub fn new(targets: impl IntoIterator<Item = BrowserTarget>) -> Self {
        let mut seen = std::collections::HashSet::new();
        let targets = targets
            .into_iter()
            .filter(|target| seen.insert(target.clone()))
            .collect();
        BrowserStart { targets }
    }

    /// Opens nothing.
    pub fn nothing() -> Self {
        BrowserStart::new([])
    }

    /// What opens, in order.
    pub fn targets(&self) -> &[BrowserTarget] {
        &self.targets
    }

    /// As kept in the database: a JSON list of the targets as texts, e.g.
    /// `["home","preset:tv"]`.
    fn to_setting(&self) -> String {
        let texts: Vec<String> = self.targets.iter().map(BrowserTarget::to_setting).collect();
        serde_json::to_string(&texts).expect("texts serialize")
    }

    /// The choice kept in the database. Before the list, one choice was
    /// kept as a bare text: `off` opens nothing, `home` the start page and
    /// `preset:<slug>` that preset. A target in the list that cannot be
    /// read is left out; anything else unreadable is the default, the
    /// start page.
    fn from_setting(value: &str) -> Self {
        if let Ok(texts) = serde_json::from_str::<Vec<String>>(value) {
            return BrowserStart::new(
                texts
                    .iter()
                    .filter_map(|text| BrowserTarget::from_setting(text)),
            );
        }
        if value == "off" {
            return BrowserStart::nothing();
        }
        BrowserTarget::from_setting(value)
            .map_or_else(BrowserStart::default, |target| BrowserStart::new([target]))
    }
}

impl Database {
    /// How long a login lasts.
    pub fn session_lifetime(&self) -> Result<Duration, DbError> {
        let seconds = self
            .setting(SESSION_LIFETIME_KEY)?
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|&seconds| seconds > 0);
        Ok(seconds.map_or(DEFAULT_SESSION_LIFETIME, Duration::from_secs))
    }

    pub fn set_session_lifetime(&mut self, lifetime: Duration) -> Result<(), DbError> {
        self.set_setting(SESSION_LIFETIME_KEY, &lifetime.as_secs().to_string())
    }

    /// The choices race control made in setup, as the server wrote them
    /// (opaque JSON), so they survive a restart of the service.
    pub fn setup_choices(&self) -> Result<Option<String>, DbError> {
        self.setting(SETUP_CHOICES_KEY)
    }

    pub fn set_setup_choices(&self, json: &str) -> Result<(), DbError> {
        self.write_setting(SETUP_CHOICES_KEY, json)
    }

    /// Whether everyone without a login has race control's rights; off
    /// unless switched on (anything but `on` stored is off).
    pub fn open_race_control(&self) -> Result<bool, DbError> {
        Ok(self.setting(OPEN_RACE_CONTROL_KEY)?.as_deref() == Some("on"))
    }

    pub fn set_open_race_control(&mut self, open: bool) -> Result<(), DbError> {
        self.set_setting(OPEN_RACE_CONTROL_KEY, if open { "on" } else { "off" })
    }

    /// The address displays and phones reach the service at, as
    /// administrators fixed it (e.g. `http://slotpilot.local:8080`); `None`
    /// while the service is to work it out itself, also with nothing
    /// stored. The server checks and normalises it before it is kept.
    pub fn display_address(&self) -> Result<Option<String>, DbError> {
        Ok(self
            .setting(DISPLAY_ADDRESS_KEY)?
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty()))
    }

    /// Fixes the address for displays, or with `None` leaves it to the
    /// service again.
    pub fn set_display_address(&mut self, address: Option<&str>) -> Result<(), DbError> {
        match address {
            Some(address) => self.set_setting(DISPLAY_ADDRESS_KEY, address),
            None => {
                self.conn()
                    .execute("DELETE FROM settings WHERE key = ?1", [DISPLAY_ADDRESS_KEY])?;
                Ok(())
            }
        }
    }

    /// What to open in a browser once the service has started; the start
    /// page unless set otherwise. A choice an earlier version stored is
    /// read as the list it stands for; saving writes the list.
    pub fn browser_start(&self) -> Result<BrowserStart, DbError> {
        Ok(self
            .setting(BROWSER_START_KEY)?
            .map_or_else(BrowserStart::default, |value| {
                BrowserStart::from_setting(&value)
            }))
    }

    pub fn set_browser_start(&mut self, start: &BrowserStart) -> Result<(), DbError> {
        self.set_setting(BROWSER_START_KEY, &start.to_setting())
    }

    /// The speech output for every display; the defaults (every kind of
    /// speaker, every event) unless set or if what is stored cannot be read,
    /// and for each field missing from what is stored. Settings an earlier
    /// version stored are read as the table they stand for.
    pub fn speech_settings(&self) -> Result<SpeechSettings, DbError> {
        Ok(self
            .setting(SPEECH_KEY)?
            .and_then(|json| serde_json::from_str(&json).ok())
            .and_then(read_speech_settings)
            .unwrap_or_default())
    }

    pub fn set_speech_settings(&mut self, settings: &SpeechSettings) -> Result<(), DbError> {
        let json = serde_json::to_string(settings).expect("speech settings serialize");
        self.set_setting(SPEECH_KEY, &json)
    }

    /// The web addresses (origins such as `http://overlay.local:3000`) whose
    /// pages may call every endpoint with an API token; none unless set, or
    /// if what is stored cannot be read. The server checks the addresses
    /// before storing them.
    pub fn cors_origins(&self) -> Result<Vec<String>, DbError> {
        Ok(self
            .setting(CORS_ORIGINS_KEY)?
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default())
    }

    pub fn set_cors_origins(&mut self, origins: &[String]) -> Result<(), DbError> {
        let json = serde_json::to_string(origins).expect("origins serialize");
        self.set_setting(CORS_ORIGINS_KEY, &json)
    }

    /// The design of certificates chosen last, offered first: one built
    /// in or one of one's own. The classic design until one is chosen,
    /// also for a database from before designs of one's own, or if what is
    /// kept names none. Whether a design of one's own still exists is for
    /// the caller to find out.
    pub fn certificate_choice(&self) -> Result<CertificateChoice, DbError> {
        Ok(self
            .setting(CERTIFICATE_DESIGN_KEY)?
            .map(|value| CertificateChoice::from_setting(&value))
            .unwrap_or_default())
    }

    /// Keeps `choice` as the design of certificates chosen last.
    pub fn set_certificate_choice(&mut self, choice: &CertificateChoice) -> Result<(), DbError> {
        self.set_setting(CERTIFICATE_DESIGN_KEY, choice.as_setting())
    }

    /// The theme chosen for each area; the standard in both until one is
    /// chosen, also for a database from before themes, or if what is
    /// stored cannot be read.
    pub fn appearance(&self) -> Result<Appearance, DbError> {
        Ok(self
            .setting(APPEARANCE_KEY)?
            .map(|json| Appearance::from_setting(&json))
            .unwrap_or_default())
    }

    /// Keeps the theme chosen for each area as given; the server checks
    /// the ids first.
    pub fn set_appearance(&mut self, appearance: &Appearance) -> Result<(), DbError> {
        let json = serde_json::to_string(appearance).expect("the appearance serializes");
        self.set_setting(APPEARANCE_KEY, &json)
    }

    /// How many days the entries of the command log are kept; `None`:
    /// forever, unless set or if what is stored cannot be read.
    pub fn command_log_days(&self) -> Result<Option<u32>, DbError> {
        Ok(self
            .setting(COMMAND_LOG_DAYS_KEY)?
            .and_then(|value| value.parse().ok())
            .filter(|&days| days > 0))
    }

    pub fn set_command_log_days(&mut self, days: Option<u32>) -> Result<(), DbError> {
        self.set_setting(COMMAND_LOG_DAYS_KEY, &days.unwrap_or(0).to_string())
    }

    /// How much slower than the median a lap may be, in percent, before
    /// the consistency rating of results leaves it out; 50 unless set, or
    /// if what is stored cannot be read.
    pub fn consistency_outlier_percent(&self) -> Result<u32, DbError> {
        Ok(self
            .setting(OUTLIER_PERCENT_KEY)?
            .and_then(|value| value.parse().ok())
            .filter(|percent| OUTLIER_PERCENTS.contains(percent))
            .unwrap_or(DEFAULT_OUTLIER_PERCENT))
    }

    /// Sets the threshold of [`Database::consistency_outlier_percent`],
    /// one of [`OUTLIER_PERCENTS`].
    pub fn set_consistency_outlier_percent(&mut self, percent: u32) -> Result<(), DbError> {
        self.set_setting(OUTLIER_PERCENT_KEY, &percent.to_string())
    }

    /// Whether laps driven while nothing is measured go into the lap log;
    /// they do unless set otherwise.
    pub fn free_driving_counts(&self) -> Result<bool, DbError> {
        Ok(self.setting(FREE_DRIVING_KEY)?.as_deref() != Some("off"))
    }

    pub fn set_free_driving_counts(&mut self, count: bool) -> Result<(), DbError> {
        self.set_setting(FREE_DRIVING_KEY, if count { "on" } else { "off" })
    }

    /// The firmware update last begun, as the service keeps it (JSON), so
    /// that it survives a restart of the service.
    pub fn firmware_update(&self) -> Result<Option<String>, DbError> {
        self.setting(FIRMWARE_UPDATE_KEY)
    }

    pub fn set_firmware_update(&mut self, json: &str) -> Result<(), DbError> {
        self.set_setting(FIRMWARE_UPDATE_KEY, json)
    }

    /// Forgets the firmware update kept, e.g. one from a backup restored.
    pub fn forget_firmware_update(&mut self) -> Result<(), DbError> {
        self.conn()
            .execute("DELETE FROM settings WHERE key = ?1", [FIRMWARE_UPDATE_KEY])?;
        Ok(())
    }

    pub(crate) fn setting(&self, key: &str) -> Result<Option<String>, DbError> {
        Ok(self
            .conn()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    pub(crate) fn set_setting(&mut self, key: &str, value: &str) -> Result<(), DbError> {
        self.write_setting(key, value)
    }

    /// Writes a setting, also as a part of [`Database::atomically`].
    fn write_setting(&self, key: &str, value: &str) -> Result<(), DbError> {
        self.conn().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::certificates::CertificateDesign;

    #[test]
    fn the_session_lifetime_defaults_to_12_hours_and_can_change() {
        let mut db = Database::open_in_memory().unwrap();
        assert_eq!(db.session_lifetime().unwrap(), DEFAULT_SESSION_LIFETIME);
        db.set_session_lifetime(Duration::from_secs(600)).unwrap();
        assert_eq!(db.session_lifetime().unwrap(), Duration::from_secs(600));
    }

    #[test]
    fn a_broken_session_lifetime_falls_back_to_the_default() {
        let mut db = Database::open_in_memory().unwrap();
        db.set_setting(SESSION_LIFETIME_KEY, "soon").unwrap();
        assert_eq!(db.session_lifetime().unwrap(), DEFAULT_SESSION_LIFETIME);
        db.set_setting(SESSION_LIFETIME_KEY, "0").unwrap();
        assert_eq!(db.session_lifetime().unwrap(), DEFAULT_SESSION_LIFETIME);
    }

    #[test]
    fn the_certificate_choice_is_classic_until_one_is_chosen() {
        let mut db = Database::open_in_memory().unwrap();
        let classic = CertificateChoice::Builtin(CertificateDesign::Classic);
        assert_eq!(db.certificate_choice().unwrap(), classic);
        db.set_setting(CERTIFICATE_DESIGN_KEY, "").unwrap();
        assert_eq!(db.certificate_choice().unwrap(), classic);
        db.set_setting(CERTIFICATE_DESIGN_KEY, "Baroque!").unwrap();
        assert_eq!(db.certificate_choice().unwrap(), classic);
    }

    #[test]
    fn a_certificate_choice_reads_as_it_was_kept() {
        let mut db = Database::open_in_memory().unwrap();
        for choice in [
            CertificateChoice::Builtin(CertificateDesign::Retro),
            CertificateChoice::Own("club-frame/frame".to_owned()),
            CertificateChoice::Builtin(CertificateDesign::Kids),
        ] {
            db.set_certificate_choice(&choice).unwrap();
            assert_eq!(db.certificate_choice().unwrap(), choice);
        }
    }

    /// How older versions read the setting: the name of a design they
    /// know, else the classic one.
    fn read_by_older_versions(db: &Database) -> CertificateDesign {
        db.setting(CERTIFICATE_DESIGN_KEY)
            .unwrap()
            .and_then(|value| CertificateDesign::from_str(&value))
            .unwrap_or_default()
    }

    #[test]
    fn a_design_kept_the_old_way_is_the_choice_built_in() {
        let mut db = Database::open_in_memory().unwrap();
        db.set_setting(CERTIFICATE_DESIGN_KEY, "minimal").unwrap();
        assert_eq!(
            db.certificate_choice().unwrap(),
            CertificateChoice::Builtin(CertificateDesign::Minimal)
        );
        db.set_certificate_choice(&CertificateDesign::Motorsport.into())
            .unwrap();
        assert_eq!(read_by_older_versions(&db), CertificateDesign::Motorsport);
    }

    /// A design of one's own is one older versions do not know, so they
    /// offer the classic one; the value kept stays.
    #[test]
    fn a_design_of_ones_own_is_classic_to_older_versions() {
        let mut db = Database::open_in_memory().unwrap();
        let own = CertificateChoice::Own("club-frame/frame".to_owned());
        db.set_certificate_choice(&own).unwrap();
        assert_eq!(read_by_older_versions(&db), CertificateDesign::Classic);
        assert_eq!(db.certificate_choice().unwrap(), own);
    }

    #[test]
    fn the_appearance_is_the_standard_in_both_areas_until_chosen() {
        let mut db = Database::open_in_memory().unwrap();
        assert_eq!(db.appearance().unwrap(), Appearance::default());
        assert_eq!(Appearance::default().display, None);
        assert_eq!(Appearance::default().interface, None);
        let chosen = Appearance {
            display: Some("slotpilot-neon".to_owned()),
            interface: None,
        };
        db.set_appearance(&chosen).unwrap();
        assert_eq!(db.appearance().unwrap(), chosen);
        let both = Appearance {
            display: Some("club/colours".to_owned()),
            interface: Some("slotpilot-scanner".to_owned()),
        };
        db.set_appearance(&both).unwrap();
        assert_eq!(db.appearance().unwrap(), both);
        assert_eq!(
            db.setting(APPEARANCE_KEY).unwrap().unwrap(),
            r#"{"display":"club/colours","interface":"slotpilot-scanner"}"#
        );
    }

    #[test]
    fn an_unreadable_appearance_is_the_standard() {
        let mut db = Database::open_in_memory().unwrap();
        for broken in [
            "not json",
            "[]",
            "null",
            r#"{"display": 5, "interface": "club"}"#,
        ] {
            db.set_setting(APPEARANCE_KEY, broken).unwrap();
            assert_eq!(db.appearance().unwrap(), Appearance::default(), "{broken}");
        }
        // An area left out, or given an id no theme can have, is the
        // standard; the other area keeps its theme, and what is unknown
        // is ignored.
        db.set_setting(
            APPEARANCE_KEY,
            r#"{"interface": "club/colours", "layout": "x"}"#,
        )
        .unwrap();
        let only_interface = Appearance {
            display: None,
            interface: Some("club/colours".to_owned()),
        };
        assert_eq!(db.appearance().unwrap(), only_interface);
        for no_theme in ["../club", "", "Club", "standard", "club/", "a/b/c"] {
            let stored = serde_json::json!({"display": no_theme, "interface": "club/colours"});
            db.set_setting(APPEARANCE_KEY, &stored.to_string()).unwrap();
            assert_eq!(db.appearance().unwrap(), only_interface, "{no_theme}");
        }
    }

    #[test]
    fn allowed_origins_are_none_until_set() {
        let mut db = Database::open_in_memory().unwrap();
        assert!(db.cors_origins().unwrap().is_empty());
        let origins = vec!["http://overlay.local:3000".to_owned()];
        db.set_cors_origins(&origins).unwrap();
        assert_eq!(db.cors_origins().unwrap(), origins);
        db.set_setting(CORS_ORIGINS_KEY, "not json").unwrap();
        assert!(db.cors_origins().unwrap().is_empty());
    }

    #[test]
    fn the_command_log_is_kept_forever_until_a_time_is_set() {
        let mut db = Database::open_in_memory().unwrap();
        assert_eq!(db.command_log_days().unwrap(), None);
        db.set_command_log_days(Some(90)).unwrap();
        assert_eq!(db.command_log_days().unwrap(), Some(90));
        db.set_command_log_days(None).unwrap();
        assert_eq!(db.command_log_days().unwrap(), None);
        // Never removes anything for a value that cannot be read.
        for value in ["soon", "0", "-1"] {
            db.set_setting(COMMAND_LOG_DAYS_KEY, value).unwrap();
            assert_eq!(db.command_log_days().unwrap(), None, "{value}");
        }
    }

    #[test]
    fn setup_choices_are_kept_as_written() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.setup_choices().unwrap(), None);
        db.set_setup_choices(r#"{"kind":"race"}"#).unwrap();
        db.set_setup_choices(r#"{"kind":"practice"}"#).unwrap();
        assert_eq!(
            db.setup_choices().unwrap().as_deref(),
            Some(r#"{"kind":"practice"}"#)
        );
    }

    #[test]
    fn the_firmware_update_is_kept_as_written() {
        let mut db = Database::open_in_memory().unwrap();
        assert_eq!(db.firmware_update().unwrap(), None);
        db.set_firmware_update(r#"{"state":"running"}"#).unwrap();
        db.set_firmware_update(r#"{"state":"confirming"}"#).unwrap();
        assert_eq!(
            db.firmware_update().unwrap().as_deref(),
            Some(r#"{"state":"confirming"}"#)
        );
        db.forget_firmware_update().unwrap();
        assert_eq!(db.firmware_update().unwrap(), None);
    }

    #[test]
    fn the_browser_start_is_the_start_page_until_set() {
        let mut db = Database::open_in_memory().unwrap();
        assert_eq!(db.browser_start().unwrap().targets(), [BrowserTarget::Home]);
        let tv = || BrowserTarget::Preset("tv-wohnzimmer".to_owned());
        let tower = || BrowserTarget::Preset("tower".to_owned());
        for start in [
            BrowserStart::new([BrowserTarget::Home]),
            BrowserStart::new([tv()]),
            BrowserStart::new([BrowserTarget::Home, tv(), tower()]),
            BrowserStart::nothing(),
        ] {
            db.set_browser_start(&start).unwrap();
            assert_eq!(db.browser_start().unwrap(), start);
        }
    }

    #[test]
    fn every_browser_target_opens_once_in_its_order() {
        let tv = || BrowserTarget::Preset("tv".to_owned());
        let start = BrowserStart::new([tv(), BrowserTarget::Home, tv(), BrowserTarget::Home]);
        assert_eq!(start.targets(), [tv(), BrowserTarget::Home]);
    }

    #[test]
    fn the_browser_start_is_kept_as_a_list() {
        let mut db = Database::open_in_memory().unwrap();
        db.set_browser_start(&BrowserStart::new([
            BrowserTarget::Home,
            BrowserTarget::Preset("tv".to_owned()),
        ]))
        .unwrap();
        assert_eq!(
            db.setting(BROWSER_START_KEY).unwrap().as_deref(),
            Some(r#"["home","preset:tv"]"#)
        );
        db.set_browser_start(&BrowserStart::nothing()).unwrap();
        assert_eq!(
            db.setting(BROWSER_START_KEY).unwrap().as_deref(),
            Some("[]")
        );
    }

    #[test]
    fn a_choice_of_an_earlier_version_becomes_a_list() {
        let mut db = Database::open_in_memory().unwrap();
        for (stored, targets) in [
            ("off", vec![]),
            ("home", vec![BrowserTarget::Home]),
            (
                "preset:tv-wohnzimmer",
                vec![BrowserTarget::Preset("tv-wohnzimmer".to_owned())],
            ),
        ] {
            db.set_setting(BROWSER_START_KEY, stored).unwrap();
            let start = db.browser_start().unwrap();
            assert_eq!(start.targets(), targets, "{stored}");
            // Saved again, it is kept in the new form.
            db.set_browser_start(&start).unwrap();
            assert!(
                db.setting(BROWSER_START_KEY)
                    .unwrap()
                    .unwrap()
                    .starts_with('['),
                "{stored}"
            );
            assert_eq!(db.browser_start().unwrap(), start, "{stored}");
        }
    }

    #[test]
    fn the_outlier_threshold_is_fifty_percent_until_set() {
        let mut db = Database::open_in_memory().unwrap();
        assert_eq!(db.consistency_outlier_percent().unwrap(), 50);
        db.set_consistency_outlier_percent(80).unwrap();
        assert_eq!(db.consistency_outlier_percent().unwrap(), 80);
        for broken in ["", "x", "0", "1001", "-5"] {
            db.set_setting(OUTLIER_PERCENT_KEY, broken).unwrap();
            assert_eq!(db.consistency_outlier_percent().unwrap(), 50, "{broken}");
        }
    }

    #[test]
    fn a_broken_browser_start_is_the_start_page() {
        let mut db = Database::open_in_memory().unwrap();
        for value in ["soon", "preset:", "preset", "", "OFF", "{}", "[1]x"] {
            db.set_setting(BROWSER_START_KEY, value).unwrap();
            assert_eq!(
                db.browser_start().unwrap(),
                BrowserStart::default(),
                "{value}"
            );
        }
    }

    #[test]
    fn a_browser_target_that_cannot_be_read_is_left_out() {
        let mut db = Database::open_in_memory().unwrap();
        db.set_setting(
            BROWSER_START_KEY,
            r#"["soon","preset:","preset:tv","home"]"#,
        )
        .unwrap();
        assert_eq!(
            db.browser_start().unwrap().targets(),
            [BrowserTarget::Preset("tv".to_owned()), BrowserTarget::Home]
        );
    }

    #[test]
    fn the_display_address_is_worked_out_until_one_is_fixed() {
        let mut db = Database::open_in_memory().unwrap();
        assert_eq!(db.display_address().unwrap(), None);
        db.set_display_address(Some("http://slotpilot.local:8080"))
            .unwrap();
        assert_eq!(
            db.display_address().unwrap().as_deref(),
            Some("http://slotpilot.local:8080")
        );
        db.set_display_address(None).unwrap();
        assert_eq!(db.display_address().unwrap(), None);
        db.set_setting(DISPLAY_ADDRESS_KEY, " ").unwrap();
        assert_eq!(db.display_address().unwrap(), None);
    }

    #[test]
    fn race_control_is_closed_to_those_without_a_login_until_opened() {
        let mut db = Database::open_in_memory().unwrap();
        assert!(!db.open_race_control().unwrap());
        db.set_open_race_control(true).unwrap();
        assert!(db.open_race_control().unwrap());
        db.set_open_race_control(false).unwrap();
        assert!(!db.open_race_control().unwrap());
        for broken in ["yes", "true", ""] {
            db.set_setting(OPEN_RACE_CONTROL_KEY, broken).unwrap();
            assert!(!db.open_race_control().unwrap(), "{broken}");
        }
    }

    #[test]
    fn a_stored_off_stays_off() {
        let mut db = Database::open_in_memory().unwrap();
        db.set_setting(BROWSER_START_KEY, "off").unwrap();
        assert_eq!(db.browser_start().unwrap(), BrowserStart::nothing());
    }

    #[test]
    fn everything_speaks_every_event_until_set() {
        let mut db = Database::open_in_memory().unwrap();
        let settings = db.speech_settings().unwrap();
        assert_eq!(settings, SpeechSettings::default());
        assert!(settings.speak);
        assert_eq!(settings.entries, default_entries());
        assert_eq!(settings.fallback_after_s, 5);
        let changed = SpeechSettings {
            speak: false,
            entries: default_entries().split_off(1),
            fallback_after_s: 7,
            muted: ["fastest_lap".to_owned(), "lap_completed".to_owned()].into(),
            short: ["finished".to_owned()].into(),
            prepare: false,
            pronunciations: [(
                "de".to_owned(),
                [("Chaos".to_owned(), "Kaos".to_owned())].into(),
            )]
            .into(),
        };
        db.set_speech_settings(&changed).unwrap();
        assert_eq!(db.speech_settings().unwrap(), changed);
    }

    /// The speech settings read from `json`.
    fn speech_stored(json: &str) -> SpeechSettings {
        let mut db = Database::open_in_memory().unwrap();
        db.set_setting(SPEECH_KEY, json).unwrap();
        db.speech_settings().unwrap()
    }

    #[test]
    fn broken_speech_settings_fall_back_to_the_defaults() {
        assert_eq!(speech_stored("not json"), SpeechSettings::default());
        assert_eq!(speech_stored("[]"), SpeechSettings::default());
        // Missing fields get their defaults.
        let settings = speech_stored(r#"{"muted": ["penalty"]}"#);
        assert_eq!(settings.pronunciations["de"]["Chaos"], "Kaos");
        assert_eq!(settings.muted, ["penalty".to_owned()].into());
        assert_eq!(
            settings,
            SpeechSettings {
                muted: settings.muted.clone(),
                ..SpeechSettings::default()
            }
        );
        // An unknown choice costs the choice only.
        let settings = speech_stored(r#"{"output": "loud", "prepare": false}"#);
        assert_eq!(settings.entries, default_entries());
        assert!(settings.speak && !settings.prepare);
    }

    #[test]
    fn an_entry_of_an_unknown_kind_costs_only_itself() {
        let settings = speech_stored(
            r#"{"speak": false, "fallback_after_s": 7, "entries": [
                {"id": "parrot", "on": true, "language": null, "kind": "parrot"},
                {"id": "espeak-ng", "on": true, "language": "de", "kind": "espeak-ng"},
                7
            ]}"#,
        );
        let ids: Vec<_> = settings.entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["espeak-ng"]);
        assert!(!settings.speak);
        assert_eq!(settings.fallback_after_s, 7);
        // An empty table stays one.
        assert_eq!(speech_stored(r#"{"entries": []}"#).entries, []);
    }

    #[test]
    fn a_time_saved_stays_when_the_default_changes() {
        // 3 s was the default when tables were first saved.
        let settings = speech_stored(r#"{"fallback_after_s": 3, "entries": []}"#);
        assert_eq!(settings.fallback_after_s, 3);
    }

    #[test]
    fn a_time_out_of_range_is_brought_into_it() {
        for (stored, seconds) in [("0", 1), ("99", 15), ("-1", 5), ("\"x\"", 5)] {
            let json = format!(r#"{{"fallback_after_s": {stored}}}"#);
            assert_eq!(speech_stored(&json).fallback_after_s, seconds, "{stored}");
        }
    }
}
