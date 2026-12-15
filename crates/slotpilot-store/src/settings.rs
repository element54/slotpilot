//! Service settings stored in the database, each with a default.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::certificates::CertificateDesign;
use crate::db::{Database, DbError};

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
/// The sessions with OSRP devices by link; the single session kept before
/// (`osrp_session`) is no longer read.
const OSRP_SESSIONS_KEY: &str = "osrp_sessions";

/// Who speaks the announcements of the displays.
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
#[cfg_attr(
    feature = "openapi",
    derive(utoipa::ToSchema),
    schema(as = SpeechSettingsInput)
)]
pub struct SpeechSettings {
    /// Who speaks announcements, if anyone; signal tones do not depend on
    /// it.
    pub output: SpeechOutput,
    /// The kinds of race event no display speaks, e.g. `fastest_lap`.
    pub muted: BTreeSet<String>,
    /// The kinds of race event spoken in their short form: the drivers'
    /// names but no times, positions or numbers.
    pub short: BTreeSet<String>,
    /// Whether announcements without times are prepared ahead for the
    /// drivers on the track.
    pub prepare: bool,
    /// The voice of the service that speaks each language, by language
    /// code (a Piper voice's id or `espeak-ng`); a language left out gets
    /// the default voice.
    pub voices: BTreeMap<String, String>,
    /// How Piper is told to pronounce words it reads wrong: by language
    /// code, each word or phrase with how to write it so that it sounds
    /// right, e.g. `Chaos` as `Kaos`. Whole words, in any case; the texts
    /// shown stay as they are.
    pub pronunciations: BTreeMap<String, BTreeMap<String, String>>,
}

impl Default for SpeechSettings {
    fn default() -> Self {
        SpeechSettings {
            output: SpeechOutput::Auto,
            muted: BTreeSet::new(),
            short: BTreeSet::new(),
            prepare: true,
            voices: BTreeMap::new(),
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
fn over_defaults(stored: serde_json::Value) -> Option<SpeechSettings> {
    let serde_json::Value::Object(stored) = stored else {
        return None;
    };
    let mut settings = serde_json::to_value(SpeechSettings::default()).ok()?;
    settings.as_object_mut()?.extend(stored);
    serde_json::from_value(settings).ok()
}

/// What the service opens in a browser on the machine it runs on, once it
/// has started.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum BrowserStart {
    /// Nothing.
    Off,
    /// The start page: race control. The default, also for a service that
    /// never stored a choice.
    #[default]
    Home,
    /// A preset of a race view, by its slug.
    Preset(String),
}

impl BrowserStart {
    /// As kept in the database: `off`, `home` or `preset:<slug>`.
    fn to_setting(&self) -> String {
        match self {
            BrowserStart::Off => "off".to_owned(),
            BrowserStart::Home => "home".to_owned(),
            BrowserStart::Preset(slug) => format!("preset:{slug}"),
        }
    }

    /// The choice kept in the database; anything unreadable is the default,
    /// the start page.
    fn from_setting(value: &str) -> Self {
        match value.split_once(':') {
            Some(("preset", slug)) if !slug.is_empty() => BrowserStart::Preset(slug.to_owned()),
            _ if value == "off" => BrowserStart::Off,
            _ if value == "home" => BrowserStart::Home,
            _ => BrowserStart::default(),
        }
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

    pub fn set_setup_choices(&mut self, json: &str) -> Result<(), DbError> {
        self.set_setting(SETUP_CHOICES_KEY, json)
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
    /// page unless set otherwise.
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

    /// The speech output for every display; the defaults (automatic, every event,
    /// default voices) unless set or if what is stored cannot be read, and
    /// for each field missing from what is stored.
    pub fn speech_settings(&self) -> Result<SpeechSettings, DbError> {
        Ok(self
            .setting(SPEECH_KEY)?
            .and_then(|json| serde_json::from_str(&json).ok())
            .and_then(over_defaults)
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

    /// The design of certificates printed last, offered first; classic
    /// until one was printed or if the one kept is unknown.
    pub fn certificate_design(&self) -> Result<CertificateDesign, DbError> {
        Ok(self
            .setting(CERTIFICATE_DESIGN_KEY)?
            .and_then(|value| CertificateDesign::from_str(&value))
            .unwrap_or_default())
    }

    pub fn set_certificate_design(&mut self, design: CertificateDesign) -> Result<(), DbError> {
        self.set_setting(CERTIFICATE_DESIGN_KEY, design.as_str())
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

    /// The firmware update last begun, as the service keeps it (JSON), so
    /// that it survives a restart of the service.
    pub fn firmware_update(&self) -> Result<Option<String>, DbError> {
        self.setting(FIRMWARE_UPDATE_KEY)
    }

    pub fn set_firmware_update(&mut self, json: &str) -> Result<(), DbError> {
        self.set_setting(FIRMWARE_UPDATE_KEY, json)
    }

    /// The sessions the service has with OSRP devices, as the service
    /// keeps them (JSON: the device, its uid and the session id), by the
    /// device's link (`serial:<port>`, `tcp:<uid>`, …), so that after a
    /// restart it goes on with them instead of being locked out until the
    /// device ends them. Unreadable, they count as none.
    pub fn osrp_sessions(&self) -> Result<BTreeMap<String, String>, DbError> {
        Ok(self
            .setting(OSRP_SESSIONS_KEY)?
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default())
    }

    /// The session kept with the device at `link`.
    pub fn osrp_session(&self, link: &str) -> Result<Option<String>, DbError> {
        Ok(self.osrp_sessions()?.remove(link))
    }

    /// Keeps `json` as the session with the device at `link`, replacing
    /// the one kept with it before.
    pub fn set_osrp_session(&mut self, link: &str, json: &str) -> Result<(), DbError> {
        let mut sessions = self.osrp_sessions()?;
        sessions.insert(link.to_owned(), json.to_owned());
        self.set_osrp_sessions(&sessions)
    }

    /// Forgets the session kept with the device at `link`.
    pub fn forget_osrp_session(&mut self, link: &str) -> Result<(), DbError> {
        let mut sessions = self.osrp_sessions()?;
        if sessions.remove(link).is_some() {
            self.set_osrp_sessions(&sessions)?;
        }
        Ok(())
    }

    /// Forgets every OSRP session kept.
    pub fn forget_osrp_sessions(&mut self) -> Result<(), DbError> {
        self.conn()
            .execute("DELETE FROM settings WHERE key = ?1", [OSRP_SESSIONS_KEY])?;
        Ok(())
    }

    fn set_osrp_sessions(&mut self, sessions: &BTreeMap<String, String>) -> Result<(), DbError> {
        let json = serde_json::to_string(sessions).expect("strings serialize");
        self.set_setting(OSRP_SESSIONS_KEY, &json)
    }

    /// Forgets the firmware update kept, e.g. one from a backup restored.
    pub fn forget_firmware_update(&mut self) -> Result<(), DbError> {
        self.conn()
            .execute("DELETE FROM settings WHERE key = ?1", [FIRMWARE_UPDATE_KEY])?;
        Ok(())
    }

    fn setting(&self, key: &str) -> Result<Option<String>, DbError> {
        Ok(self
            .conn()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    fn set_setting(&mut self, key: &str, value: &str) -> Result<(), DbError> {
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
    fn the_certificate_design_is_classic_until_one_is_chosen() {
        let mut db = Database::open_in_memory().unwrap();
        assert_eq!(db.certificate_design().unwrap(), CertificateDesign::Classic);
        db.set_certificate_design(CertificateDesign::Retro).unwrap();
        assert_eq!(db.certificate_design().unwrap(), CertificateDesign::Retro);
        db.set_setting(CERTIFICATE_DESIGN_KEY, "baroque").unwrap();
        assert_eq!(db.certificate_design().unwrap(), CertificateDesign::Classic);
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
        let mut db = Database::open_in_memory().unwrap();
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
    fn osrp_sessions_are_kept_per_link_until_forgotten() {
        let mut db = Database::open_in_memory().unwrap();
        assert_eq!(db.osrp_session("serial:/dev/ttyACM0").unwrap(), None);
        assert!(db.osrp_sessions().unwrap().is_empty());
        db.set_osrp_session("serial:/dev/ttyACM0", r#"{"session":"1"}"#)
            .unwrap();
        db.set_osrp_session("tcp:F00D", r#"{"session":"2"}"#)
            .unwrap();
        db.set_osrp_session("serial:/dev/ttyACM0", r#"{"session":"3"}"#)
            .unwrap();
        assert_eq!(
            db.osrp_session("serial:/dev/ttyACM0").unwrap().as_deref(),
            Some(r#"{"session":"3"}"#)
        );
        assert_eq!(
            db.osrp_sessions().unwrap(),
            BTreeMap::from([
                (
                    "serial:/dev/ttyACM0".to_owned(),
                    r#"{"session":"3"}"#.to_owned()
                ),
                ("tcp:F00D".to_owned(), r#"{"session":"2"}"#.to_owned()),
            ])
        );
        db.forget_osrp_session("serial:/dev/ttyACM0").unwrap();
        assert_eq!(db.osrp_session("serial:/dev/ttyACM0").unwrap(), None);
        assert!(db.osrp_session("tcp:F00D").unwrap().is_some());
        db.forget_osrp_sessions().unwrap();
        assert!(db.osrp_sessions().unwrap().is_empty());
    }

    #[test]
    fn the_single_osrp_session_of_before_is_ignored() {
        let mut db = Database::open_in_memory().unwrap();
        db.set_setting(
            "osrp_session",
            r#"{"device":"serial:COM3","uid":"F00D","session":"1"}"#,
        )
        .unwrap();
        assert!(db.osrp_sessions().unwrap().is_empty());
        assert_eq!(db.osrp_session("serial:COM3").unwrap(), None);
    }

    #[test]
    fn the_browser_start_is_the_start_page_until_set() {
        let mut db = Database::open_in_memory().unwrap();
        assert_eq!(db.browser_start().unwrap(), BrowserStart::Home);
        for start in [
            BrowserStart::Home,
            BrowserStart::Preset("tv-wohnzimmer".to_owned()),
            BrowserStart::Off,
        ] {
            db.set_browser_start(&start).unwrap();
            assert_eq!(db.browser_start().unwrap(), start);
        }
    }

    #[test]
    fn a_broken_browser_start_is_the_start_page() {
        let mut db = Database::open_in_memory().unwrap();
        for value in ["soon", "preset:", "preset", "", "OFF"] {
            db.set_setting(BROWSER_START_KEY, value).unwrap();
            assert_eq!(db.browser_start().unwrap(), BrowserStart::Home, "{value}");
        }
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
        assert_eq!(db.browser_start().unwrap(), BrowserStart::Off);
    }

    #[test]
    fn speech_is_automatic_for_every_event_with_default_voices_until_set() {
        let mut db = Database::open_in_memory().unwrap();
        let settings = db.speech_settings().unwrap();
        assert_eq!(settings, SpeechSettings::default());
        assert_eq!(settings.output, SpeechOutput::Auto);
        let changed = SpeechSettings {
            output: SpeechOutput::Browser,
            muted: ["fastest_lap".to_owned(), "lap_completed".to_owned()].into(),
            short: ["finished".to_owned()].into(),
            prepare: false,
            voices: [("de".to_owned(), "de_DE-thorsten-medium".to_owned())].into(),
            pronunciations: [(
                "de".to_owned(),
                [("Chaos".to_owned(), "Kaos".to_owned())].into(),
            )]
            .into(),
        };
        db.set_speech_settings(&changed).unwrap();
        assert_eq!(db.speech_settings().unwrap(), changed);
    }

    #[test]
    fn broken_speech_settings_fall_back_to_the_defaults() {
        let mut db = Database::open_in_memory().unwrap();
        db.set_setting(SPEECH_KEY, "not json").unwrap();
        assert_eq!(db.speech_settings().unwrap(), SpeechSettings::default());
        // Missing fields get their defaults.
        db.set_setting(SPEECH_KEY, r#"{"muted": ["penalty"]}"#)
            .unwrap();
        let settings = db.speech_settings().unwrap();
        assert_eq!(settings.output, SpeechOutput::Auto);
        assert_eq!(settings.pronunciations["de"]["Chaos"], "Kaos");
        assert_eq!(settings.muted, ["penalty".to_owned()].into());
        assert!(settings.short.is_empty());
        assert!(settings.prepare);
    }
}
