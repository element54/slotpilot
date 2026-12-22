//! The folder with the profile files: `tracks/` and `races/`, one JSON
//! file per profile. Profiles are read all at once and written one at a
//! time, each in full before it replaces the old file.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use slotpilot_core::{
    FinishRule, FuelRules, PauseRules, RaceClockOnPause, RaceMode, RaceRules, RunningLapOnPause,
    StartMode, TimeEnd,
};

use crate::atomic_file::{write_atomic, write_atomic_new};
use crate::backup::{STALE_AFTER, remove_left_behind};
use crate::photos::{Photos, TrackLogo, TrackLogos};
use crate::profile::{
    ControllerChoice, DeviceId, DeviceProfile, FalseStart, Grid, LaneProfile, PracticeSettings,
    ProfileError, QualifyingSettings, RaceProfile, StartLightSettings, TrackProfile,
};

/// All profiles found in the folder, each list sorted by name.
#[derive(Debug, Default)]
pub struct Profiles {
    pub tracks: Vec<TrackProfile>,
    pub races: Vec<RaceProfile>,
    /// Files that could not be used, with the reason.
    pub problems: Vec<Problem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub path: PathBuf,
    pub message: String,
}

pub struct ProfileDir {
    root: PathBuf,
}

/// Track or race profile, and so which folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileKind {
    Track,
    Race,
}

impl ProfileKind {
    fn folder(self) -> &'static str {
        match self {
            ProfileKind::Track => TRACKS,
            ProfileKind::Race => RACES,
        }
    }

    /// The id of a new profile whose name gives none.
    fn fallback_id(self) -> &'static str {
        match self {
            ProfileKind::Track => "track",
            ProfileKind::Race => "race",
        }
    }
}

/// Why a profile was not written or deleted.
#[derive(Debug)]
pub enum SaveError {
    /// The id cannot be a file name, e.g. it contains a `/`.
    InvalidId,
    /// No profile file with that id.
    NotFound,
    /// A profile file with that id exists already.
    Exists,
    /// The profile breaks a rule of the file format.
    Invalid(ProfileError),
    Io(io::Error),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SaveError::InvalidId => write!(f, "the id cannot be a file name"),
            SaveError::NotFound => write!(f, "no such profile"),
            SaveError::Exists => write!(f, "a profile with this id exists already"),
            SaveError::Invalid(error) => write!(f, "invalid profile: {error}"),
            SaveError::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for SaveError {}

impl From<io::Error> for SaveError {
    fn from(error: io::Error) -> Self {
        SaveError::Io(error)
    }
}

/// Whether the profile file must be new or must exist already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Overwrite {
    New,
    Existing,
}

/// The longest id accepted, in bytes.
const MAX_ID_BYTES: usize = 100;

/// The longest id made from a name, in characters.
const MAX_SUGGESTED_ID_CHARS: usize = 40;

/// Whether `id` can safely be a file name in a profile folder on every
/// system: not empty, no folder parts, not hidden, no characters or
/// device names that Windows forbids.
pub fn is_safe_id(id: &str) -> bool {
    let forbidden = |c: char| {
        c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
    };
    !id.is_empty()
        && id.len() <= MAX_ID_BYTES
        && !id.starts_with('.')
        && !id.ends_with(['.', ' '])
        && !id.chars().any(forbidden)
        && !is_windows_device(id)
}

/// Whether Windows takes a file named `id` for a device (`CON`, `NUL`,
/// `COM1`, …), also with anything after a dot or trailing spaces.
pub(crate) fn is_windows_device(id: &str) -> bool {
    let stem = id.split('.').next().unwrap_or(id).trim_end_matches(' ');
    let stem = stem.to_ascii_uppercase();
    match stem.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" => true,
        _ => {
            (stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.len() == 4
                && stem.as_bytes()[3].is_ascii_digit()
                && stem.as_bytes()[3] != b'0'
        }
    }
}

/// `name` as an id: lower-case letters and digits joined by `-`, with
/// German umlauts spelled out; empty if nothing is left.
pub(crate) fn name_slug(name: &str) -> String {
    let mut base = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if base.len() >= MAX_SUGGESTED_ID_CHARS {
            break;
        }
        let spelled = match c {
            'ä' => "ae",
            'ö' => "oe",
            'ü' => "ue",
            'ß' => "ss",
            _ => "",
        };
        if c.is_ascii_alphanumeric() {
            base.push(c);
        } else if !spelled.is_empty() {
            base.push_str(spelled);
        } else if !base.is_empty() && !base.ends_with('-') {
            base.push('-');
        }
    }
    base.trim_end_matches('-').to_owned()
}

impl ProfileDir {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Gives `tracks/` and `races/` the default profiles, each only if it
    /// holds no profile file (`.json`) yet, e.g. on the first start or
    /// after a crash while they were written. A folder with a profile file,
    /// even one that cannot be read, is never touched.
    pub fn create_defaults(&self) -> io::Result<()> {
        let tracks = default_tracks()
            .into_iter()
            .map(|p| (p.id.clone(), p.to_json()));
        write_defaults(&self.root, TRACKS, tracks)?;
        let races = default_races()
            .into_iter()
            .map(|p| (p.id.clone(), p.to_json()));
        write_defaults(&self.root, RACES, races)
    }

    /// At the start, before [`ProfileDir::create_defaults`]: removes the
    /// hidden folders in which a start cut off by a crash was making the
    /// default profiles (`.tracks-*`, `.races-*`), once they are
    /// [`STALE_AFTER`] old; returns their names.
    pub fn remove_left_behind(&self) -> Vec<String> {
        self.remove_left_behind_with(STALE_AFTER)
    }

    fn remove_left_behind_with(&self, stale_after: Duration) -> Vec<String> {
        let ours = |name: &str| {
            [TRACKS, RACES].iter().any(|folder| {
                name.strip_prefix('.')
                    .and_then(|rest| rest.strip_prefix(folder))
                    .is_some_and(|rest| rest.starts_with('-'))
            })
        };
        remove_left_behind(&self.root, stale_after, ours, |_| false)
    }

    /// Reads every `.json` file in `tracks/` and `races/`. A missing folder
    /// counts as empty.
    pub fn load(&self) -> Profiles {
        let mut problems = Vec::new();
        let mut tracks = read_folder(
            &self.root.join(TRACKS),
            TrackProfile::from_json,
            &mut problems,
        );
        tracks.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
        let mut races = read_folder(
            &self.root.join(RACES),
            RaceProfile::from_json,
            &mut problems,
        );
        races.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
        Profiles {
            tracks,
            races,
            problems,
        }
    }

    /// Writes a new track profile as `tracks/<id>.json`. Returns the
    /// profile as written, e.g. with the name trimmed.
    pub fn create_track(&self, profile: &TrackProfile) -> Result<TrackProfile, SaveError> {
        self.save_track(profile, Overwrite::New)
    }

    /// Replaces the track profile `tracks/<id>.json`, which must exist.
    pub fn update_track(&self, profile: &TrackProfile) -> Result<TrackProfile, SaveError> {
        self.save_track(profile, Overwrite::Existing)
    }

    /// Writes a new race profile as `races/<id>.json`.
    pub fn create_race(&self, profile: &RaceProfile) -> Result<RaceProfile, SaveError> {
        self.save_race(profile, Overwrite::New)
    }

    /// Replaces the race profile `races/<id>.json`, which must exist.
    pub fn update_race(&self, profile: &RaceProfile) -> Result<RaceProfile, SaveError> {
        self.save_race(profile, Overwrite::Existing)
    }

    /// Deletes the profile file `<id>.json` of `kind`, and a track
    /// profile's logo with it.
    pub fn delete(&self, kind: ProfileKind, id: &str) -> Result<(), SaveError> {
        match fs::remove_file(self.path(kind, id)?) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(SaveError::NotFound);
            }
            result => result?,
        }
        if let (ProfileKind::Track, Some(logo)) = (kind, TrackLogo::of(id)) {
            self.track_logos().remove(logo)?;
        }
        Ok(())
    }

    /// The logos of the track profiles, beside them in `tracks/`.
    pub fn track_logos(&self) -> TrackLogos {
        Photos::track_logos(&self.root)
    }

    /// Whether a file of the profile `id` of `kind` exists (it may still be
    /// unusable).
    pub fn exists(&self, kind: ProfileKind, id: &str) -> bool {
        self.path(kind, id).is_ok_and(|path| path.is_file())
    }

    /// An id for a new profile called `name` that no file of `kind` has
    /// yet: the name in lower-case letters and digits joined by `-`, with a
    /// number added if needed.
    pub fn free_id(&self, kind: ProfileKind, name: &str) -> String {
        let base = name_slug(name);
        let base = if base.is_empty() {
            kind.fallback_id()
        } else {
            &base
        };
        let folder = self.root.join(kind.folder());
        let free = |id: &str| is_safe_id(id) && !folder.join(format!("{id}.json")).exists();
        if free(base) {
            return base.to_owned();
        }
        (2..)
            .map(|number| format!("{base}-{number}"))
            .find(|id| free(id))
            .expect("some number is free")
    }

    fn save_track(
        &self,
        profile: &TrackProfile,
        overwrite: Overwrite,
    ) -> Result<TrackProfile, SaveError> {
        // Reading back what would be written checks every rule of the file.
        let checked =
            TrackProfile::from_json(&profile.id, &profile.to_json()).map_err(SaveError::Invalid)?;
        self.save(
            ProfileKind::Track,
            &checked.id,
            &checked.to_json(),
            overwrite,
        )?;
        Ok(checked)
    }

    fn save_race(
        &self,
        profile: &RaceProfile,
        overwrite: Overwrite,
    ) -> Result<RaceProfile, SaveError> {
        let checked =
            RaceProfile::from_json(&profile.id, &profile.to_json()).map_err(SaveError::Invalid)?;
        self.save(
            ProfileKind::Race,
            &checked.id,
            &checked.to_json(),
            overwrite,
        )?;
        Ok(checked)
    }

    /// Writes `json` all at once ([`write_atomic`]), so a crash never
    /// leaves half a profile.
    fn save(
        &self,
        kind: ProfileKind,
        id: &str,
        json: &str,
        overwrite: Overwrite,
    ) -> Result<(), SaveError> {
        let path = self.path(kind, id)?;
        if overwrite == Overwrite::Existing && !path.is_file() {
            return Err(SaveError::NotFound);
        }
        match overwrite {
            Overwrite::New => write_atomic_new(&path, json.as_bytes()).map_err(|error| {
                if error.kind() == io::ErrorKind::AlreadyExists {
                    SaveError::Exists
                } else {
                    SaveError::Io(error)
                }
            }),
            Overwrite::Existing => Ok(write_atomic(&path, json.as_bytes())?),
        }
    }

    /// The file of profile `id` of `kind`, if the id is safe.
    fn path(&self, kind: ProfileKind, id: &str) -> Result<PathBuf, SaveError> {
        if !is_safe_id(id) {
            return Err(SaveError::InvalidId);
        }
        Ok(self.root.join(kind.folder()).join(format!("{id}.json")))
    }
}

pub(crate) const TRACKS: &str = "tracks";
pub(crate) const RACES: &str = "races";

/// Parses every `.json` file in `folder` with `parse(id, content)`.
fn read_folder<T>(
    folder: &Path,
    parse: impl Fn(&str, &str) -> Result<T, ProfileError>,
    problems: &mut Vec<Problem>,
) -> Vec<T> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            problems.push(Problem::new(folder, error));
            return Vec::new();
        }
    };
    let mut profiles = Vec::new();
    for entry in entries {
        let path = match entry {
            Ok(entry) => entry.path(),
            Err(error) => {
                problems.push(Problem::new(folder, error));
                continue;
            }
        };
        let is_json = path.extension().is_some_and(|ext| ext == "json");
        let Some(id) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if !is_json || !path.is_file() || id.starts_with('.') {
            continue;
        }
        // A file put there by hand under a name no profile may have:
        // its id would be refused everywhere else.
        if !is_safe_id(id) {
            problems.push(Problem::new(&path, "the file name is no usable id"));
            continue;
        }
        match fs::read_to_string(&path).map_err(|e| e.to_string()) {
            Ok(content) => match parse(id, &content) {
                Ok(profile) => profiles.push(profile),
                Err(error) => problems.push(Problem::new(&path, error)),
            },
            Err(message) => problems.push(Problem::new(&path, message)),
        }
    }
    profiles
}

/// Writes each `(id, json)` as `id.json` into the folder `name` of `root`
/// if it holds no profile file. A missing folder is written in full under
/// a hidden name and then renamed, so a crash leaves it missing, never
/// half made; one there already gets each file whole.
fn write_defaults(
    root: &Path,
    name: &str,
    files: impl Iterator<Item = (String, String)>,
) -> io::Result<()> {
    let folder = root.join(name);
    match fs::read_dir(&folder) {
        Ok(entries) => {
            let has_profile = entries.flatten().any(|entry| {
                Path::new(&entry.file_name())
                    .extension()
                    .is_some_and(|ext| ext == "json")
            });
            if !has_profile {
                for (id, json) in files {
                    write_atomic(&folder.join(format!("{id}.json")), json.as_bytes())?;
                }
            }
            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(root)?;
            let new = tempfile::Builder::new()
                .prefix(&format!(".{name}-"))
                .tempdir_in(root)?;
            for (id, json) in files {
                fs::write(new.path().join(format!("{id}.json")), json)?;
            }
            fs::rename(new.path(), &folder)?;
            // Renamed: nothing left for the temporary folder to remove.
            let _ = new.keep();
            Ok(())
        }
        Err(error) => Err(error),
    }
}

impl Problem {
    fn new(path: &Path, message: impl ToString) -> Self {
        Problem {
            path: path.to_owned(),
            message: message.to_string(),
        }
    }
}

/// The track profile created on first start.
fn default_tracks() -> Vec<TrackProfile> {
    let lane = |color: &str| LaneProfile {
        name: None,
        color: color.to_owned(),
        min_lap: Duration::from_millis(1_500),
        ..LaneProfile::default()
    };
    vec![TrackProfile {
        id: "standard".to_owned(),
        name: "2 lanes".to_owned(),
        grid: Grid::PastLine,
        lanes: vec![lane("#3b82f6"), lane("#ef4444")],
        devices: vec![DeviceProfile {
            main: true,
            ..DeviceProfile::new(
                DeviceId::new("simulator").expect("a device id"),
                "Simulator",
                ControllerChoice::default(),
            )
        }],
        buttons: Vec::new(),
        keys: Vec::new(),
        start_button_hold: crate::DEFAULT_START_BUTTON_HOLD,
        sensor_bounce: Default::default(),
    }]
}

/// The race profiles created on first start.
fn default_races() -> Vec<RaceProfile> {
    let race = |id: &str, name: &str, mode| RaceProfile {
        id: id.to_owned(),
        name: name.to_owned(),
        rules: RaceRules {
            driving_style: None,
            tires: None,
            rain: None,
            stop_and_go: Default::default(),
            ranking: Default::default(),
            knockout: None,
            mode,
            finish_rule: FinishRule::EachDriver,
            // A time race made anew ends with the metre lap.
            time_end: TimeEnd::MetreLap,
            pause: PauseRules {
                running_lap: RunningLapOnPause::Continue,
                race_clock: RaceClockOnPause::Runs,
            },
            fuel: Some(FuelRules::default()),
        },
        practice: PracticeSettings::default(),
        qualifying: QualifyingSettings::default(),
        meeting: None,
        start_lights: Some(StartLightSettings {
            race: Some(StartMode::F1),
            qualifying: Some(StartMode::F1),
            resume: None,
            power: true,
            false_start: FalseStart::Abort,
            roll_out: Duration::from_secs(2),
        }),
        penalties: Default::default(),
        pit_stops: Default::default(),
        driver_changes: Default::default(),
        lane_off_at_finish: None,
        scale: None,
        sensor_bounce_notice: true,
        start_when_ready: false,
        pursuit: None,
    };
    vec![
        race("laps-10", "10 laps", RaceMode::Laps(10)),
        race("laps-50", "50 laps", RaceMode::Laps(50)),
        race(
            "time-5min",
            "5 minutes",
            RaceMode::Time(Duration::from_secs(300)),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn write(root: &Path, relative: &str, content: &str) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn hidden_in(root: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.starts_with('.'))
            .collect();
        names.sort();
        names
    }

    #[test]
    fn folders_of_defaults_cut_off_by_a_crash_are_removed_once_old() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        write(root, ".tracks-a1b2/simulator.json", "{}");
        write(root, ".races-c3d4/standard.json", "{}");
        fs::create_dir(root.join(".races-empty")).unwrap();
        fs::write(root.join(".tracks-file"), "not a folder").unwrap();
        write(root, ".restore-x/slotpilot.db", "");
        write(root, ".other/x", "");
        write(root, "tracks/simulator.json", "{}");
        let dir = ProfileDir::new(root);
        // Still new: defaults may be under way.
        assert!(dir.remove_left_behind_with(STALE_AFTER).is_empty());
        assert_eq!(hidden_in(root).len(), 6);
        assert_eq!(
            dir.remove_left_behind_with(Duration::ZERO),
            [".races-c3d4", ".races-empty", ".tracks-a1b2"]
        );
        assert_eq!(hidden_in(root), [".other", ".restore-x", ".tracks-file"]);
        assert!(root.join("tracks/simulator.json").is_file());
        // A data folder that is not there yet has nothing to remove.
        assert!(
            ProfileDir::new(root.join("gone"))
                .remove_left_behind_with(Duration::ZERO)
                .is_empty()
        );
    }

    fn race_file(name: &str) -> String {
        let mut profile = default_races().remove(0);
        profile.name = name.to_owned();
        profile.to_json()
    }

    #[test]
    fn missing_folders_are_empty() {
        let root = tempfile::tempdir().unwrap();
        let profiles = ProfileDir::new(root.path().join("nothing")).load();
        assert!(profiles.tracks.is_empty());
        assert!(profiles.races.is_empty());
        assert!(profiles.problems.is_empty());
    }

    #[test]
    fn loads_profiles_sorted_by_name_with_the_file_name_as_id() {
        let root = tempfile::tempdir().unwrap();
        write(root.path(), "races/b.json", &race_file("Zeta"));
        write(root.path(), "races/a.json", &race_file("Alpha"));
        write(
            root.path(),
            "tracks/home.json",
            &default_tracks()[0].to_json(),
        );
        let profiles = ProfileDir::new(root.path()).load();
        let races: Vec<_> = profiles
            .races
            .iter()
            .map(|r| (r.id.as_str(), r.name.as_str()))
            .collect();
        assert_eq!(races, [("a", "Alpha"), ("b", "Zeta")]);
        assert_eq!(profiles.tracks.len(), 1);
        assert_eq!(profiles.tracks[0].id, "home");
        assert!(profiles.problems.is_empty());
    }

    #[test]
    fn bad_files_are_reported_and_skipped() {
        let root = tempfile::tempdir().unwrap();
        write(root.path(), "races/good.json", &race_file("Good"));
        write(root.path(), "races/broken.json", "{");
        write(
            root.path(),
            "tracks/swapped.json",
            &race_file("Not a track"),
        );
        let profiles = ProfileDir::new(root.path()).load();
        assert_eq!(profiles.races.len(), 1);
        assert!(profiles.tracks.is_empty());
        let mut paths: Vec<_> = profiles.problems.iter().map(|p| p.path.clone()).collect();
        paths.sort();
        assert_eq!(
            paths,
            [
                root.path().join("races/broken.json"),
                root.path().join("tracks/swapped.json"),
            ]
        );
        assert!(profiles.problems.iter().all(|p| !p.message.is_empty()));
    }

    #[test]
    fn other_files_are_ignored() {
        let root = tempfile::tempdir().unwrap();
        write(root.path(), "races/notes.txt", "not a profile");
        write(root.path(), "races/backup.json~", "{");
        fs::create_dir_all(root.path().join("races/old.json")).unwrap();
        let profiles = ProfileDir::new(root.path()).load();
        assert!(profiles.races.is_empty());
        assert!(profiles.problems.is_empty());
    }

    #[test]
    fn defaults_are_created_in_missing_folders_and_load_cleanly() {
        let root = tempfile::tempdir().unwrap();
        let dir = ProfileDir::new(root.path().join("slotpilot"));
        dir.create_defaults().unwrap();
        let profiles = dir.load();
        assert!(profiles.problems.is_empty(), "{:?}", profiles.problems);
        assert_eq!(profiles.tracks, default_tracks());
        let names: Vec<_> = profiles.races.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["10 laps", "5 minutes", "50 laps"]);
    }

    #[test]
    fn defaults_come_into_a_folder_without_profiles_and_never_beside_one() {
        let root = tempfile::tempdir().unwrap();
        // Left empty by a crash while the defaults were written.
        fs::create_dir_all(root.path().join(TRACKS)).unwrap();
        fs::write(root.path().join("tracks/standard.logo.png"), b"logo").unwrap();
        // A folder with a profile, even one that cannot be read, stays.
        fs::create_dir_all(root.path().join(RACES)).unwrap();
        fs::write(root.path().join("races/mine.json"), b"broken").unwrap();
        let dir = ProfileDir::new(root.path());
        dir.create_defaults().unwrap();
        assert_eq!(dir.load().tracks, default_tracks());
        assert_eq!(files(root.path(), RACES), ["mine.json"]);
        let hidden: Vec<_> = fs::read_dir(root.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.starts_with('.'))
            .collect();
        assert!(hidden.is_empty(), "{hidden:?}");
        assert!(
            files(root.path(), TRACKS)
                .iter()
                .all(|name| !name.starts_with('.'))
        );
    }

    #[test]
    fn files_whose_names_are_no_safe_id_are_not_loaded() {
        let (root, dir) = dir_with_defaults();
        let json = default_tracks()[0].to_json();
        for name in [".standard.json", "con.json", "trailing .json"] {
            fs::write(root.path().join(TRACKS).join(name), &json).unwrap();
        }
        let profiles = dir.load();
        let ids: Vec<_> = profiles
            .tracks
            .iter()
            .map(|track| track.id.as_str())
            .collect();
        assert_eq!(ids, ["standard"]);
        // Hidden files are passed over in silence, the others reported.
        assert_eq!(profiles.problems.len(), 2, "{:?}", profiles.problems);
    }

    #[test]
    fn default_time_races_end_with_the_metre_lap() {
        let races = default_races();
        let time = races.iter().find(|race| race.id == "time-5min").unwrap();
        assert!(time.rules.ends_with_metre_lap());
        assert!(
            races
                .iter()
                .all(|race| race.rules.time_end == TimeEnd::MetreLap)
        );
    }

    #[test]
    fn default_races_have_start_lights_but_not_before_resuming() {
        for race in default_races() {
            assert_eq!(
                race.start_lights,
                Some(StartLightSettings {
                    race: Some(StartMode::F1),
                    qualifying: Some(StartMode::F1),
                    resume: None,
                    power: true,
                    false_start: FalseStart::Abort,
                    roll_out: Duration::from_secs(2),
                }),
                "{}",
                race.id
            );
        }
    }

    fn dir_with_defaults() -> (tempfile::TempDir, ProfileDir) {
        let root = tempfile::tempdir().unwrap();
        let dir = ProfileDir::new(root.path());
        dir.create_defaults().unwrap();
        (root, dir)
    }

    /// The names of the files in `folder`, sorted, hidden ones included.
    fn files(root: &Path, folder: &str) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(root.join(folder))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn new_profiles_are_written_as_files_and_load_again() {
        let (root, dir) = dir_with_defaults();
        let mut track = default_tracks().remove(0);
        track.id = "club".into();
        track.name = "  Club track ".into();
        let written = dir.create_track(&track).unwrap();
        assert_eq!(written.name, "Club track");

        let mut race = default_races().remove(0);
        race.id = "laps-3".into();
        race.rules.mode = RaceMode::Laps(3);
        dir.create_race(&race).unwrap();

        let profiles = dir.load();
        assert!(profiles.problems.is_empty(), "{:?}", profiles.problems);
        assert!(profiles.tracks.contains(&written));
        assert!(profiles.races.contains(&race));
        // No temporary files are left behind.
        assert_eq!(files(root.path(), "tracks"), ["club.json", "standard.json"]);
    }

    #[test]
    fn files_are_written_the_way_people_edit_them() {
        let (root, dir) = dir_with_defaults();
        let mut track = default_tracks().remove(0);
        track.id = "club".into();
        track.lanes[0].min_lap = Duration::from_millis(2_250);
        dir.create_track(&track).unwrap();
        let text = fs::read_to_string(root.path().join("tracks/club.json")).unwrap();
        assert!(
            text.contains("\n  \"format\": \"slotpilot.track\",\n"),
            "{text}"
        );
        assert!(text.contains("\"min_lap_s\": 2.25"), "{text}");
        assert!(text.ends_with("}\n"));
    }

    #[cfg(unix)]
    #[test]
    fn written_files_get_the_usual_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let (root, dir) = dir_with_defaults();
        let mut track = default_tracks().remove(0);
        track.id = "club".into();
        dir.create_track(&track).unwrap();
        let mode = |name: &str| {
            let path = root.path().join("tracks").join(name);
            fs::metadata(path).unwrap().permissions().mode()
        };
        // As if written by hand, with the same umask.
        assert_eq!(mode("club.json"), mode("standard.json"));
    }

    #[test]
    fn creating_never_replaces_an_existing_file() {
        let (_root, dir) = dir_with_defaults();
        let track = default_tracks().remove(0);
        assert!(matches!(dir.create_track(&track), Err(SaveError::Exists)));
        let race = default_races().remove(0);
        assert!(matches!(dir.create_race(&race), Err(SaveError::Exists)));
    }

    #[test]
    fn updating_replaces_an_existing_file_only() {
        let (_root, dir) = dir_with_defaults();
        let mut race = default_races().remove(0);
        race.name = "Ten laps".into();
        dir.update_race(&race).unwrap();
        let loaded = dir.load();
        assert!(
            loaded
                .races
                .iter()
                .any(|r| r.id == race.id && r.name == "Ten laps")
        );

        race.id = "missing".into();
        assert!(matches!(dir.update_race(&race), Err(SaveError::NotFound)));
        let mut track = default_tracks().remove(0);
        track.id = "missing".into();
        assert!(matches!(dir.update_track(&track), Err(SaveError::NotFound)));
        assert!(!dir.root().join("races/missing.json").exists());
    }

    #[test]
    fn invalid_profiles_are_not_written() {
        let (_root, dir) = dir_with_defaults();
        let mut track = default_tracks().remove(0);
        track.id = "empty".into();
        track.lanes.clear();
        assert!(matches!(
            dir.create_track(&track),
            Err(SaveError::Invalid(_))
        ));
        let mut race = default_races().remove(0);
        race.name = " ".into();
        assert!(matches!(dir.update_race(&race), Err(SaveError::Invalid(_))));
        assert!(!dir.root().join("tracks/empty.json").exists());
        assert_eq!(dir.load().races[0].name, "10 laps");
    }

    #[test]
    fn profiles_are_deleted() {
        let (root, dir) = dir_with_defaults();
        dir.delete(ProfileKind::Race, "laps-50").unwrap();
        assert_eq!(
            files(root.path(), "races"),
            ["laps-10.json", "time-5min.json"]
        );
        assert!(matches!(
            dir.delete(ProfileKind::Race, "laps-50"),
            Err(SaveError::NotFound)
        ));
        assert!(matches!(
            dir.delete(ProfileKind::Track, "laps-10"),
            Err(SaveError::NotFound)
        ));
    }

    fn png() -> Vec<u8> {
        crate::photos::tests::png()
    }

    #[test]
    fn deleting_a_track_profile_deletes_its_logo() {
        let (root, dir) = dir_with_defaults();
        let mut track = default_tracks().remove(0);
        track.id = "club".into();
        dir.create_track(&track).unwrap();
        let logos = dir.track_logos();
        logos.save(TrackLogo::of("club").unwrap(), &png()).unwrap();
        logos
            .save(TrackLogo::of("standard").unwrap(), &png())
            .unwrap();
        assert_eq!(
            files(root.path(), "tracks"),
            [
                "club.json",
                "club.logo.png",
                "standard.json",
                "standard.logo.png"
            ]
        );
        // The loader reads only the profiles.
        let profiles = dir.load();
        assert_eq!(profiles.tracks.len(), 2);
        assert!(profiles.problems.is_empty(), "{:?}", profiles.problems);

        dir.delete(ProfileKind::Track, "club").unwrap();
        assert_eq!(
            files(root.path(), "tracks"),
            ["standard.json", "standard.logo.png"]
        );
    }

    #[test]
    fn whether_a_profile_exists() {
        let (_root, dir) = dir_with_defaults();
        assert!(dir.exists(ProfileKind::Track, "standard"));
        assert!(!dir.exists(ProfileKind::Race, "standard"));
        assert!(!dir.exists(ProfileKind::Track, "../tracks/standard"));
    }

    #[test]
    fn ids_cannot_leave_the_profile_folder() {
        let (root, dir) = dir_with_defaults();
        fs::write(root.path().join("secret.json"), "{}").unwrap();
        for id in [
            "../secret",
            "a/b",
            "a\\b",
            "",
            ".hidden",
            "..",
            "c:x",
            "x.",
            "a\0b",
            // Device names on Windows, whatever follows a dot.
            "con",
            "NUL",
            "Aux.backup",
            "com1",
            "lpt9",
            "prn ",
        ] {
            assert!(!is_safe_id(id), "{id:?}");
            assert!(
                matches!(dir.delete(ProfileKind::Race, id), Err(SaveError::InvalidId)),
                "{id:?}"
            );
            let mut track = default_tracks().remove(0);
            track.id = id.to_owned();
            assert!(matches!(
                dir.create_track(&track),
                Err(SaveError::InvalidId)
            ));
        }
        assert!(root.path().join("secret.json").exists());
        for id in [
            "laps-10", "My Track", "kurs_2", "Ü-Bahn", "console", "com10", "com",
        ] {
            assert!(is_safe_id(id), "{id:?}");
        }
        assert!(!is_safe_id(&"x".repeat(101)));
    }

    #[test]
    fn free_ids_follow_the_name() {
        let (_root, dir) = dir_with_defaults();
        assert_eq!(
            dir.free_id(ProfileKind::Race, "Long race (2h)"),
            "long-race-2h"
        );
        assert_eq!(dir.free_id(ProfileKind::Race, "10 laps"), "10-laps");
        assert_eq!(dir.free_id(ProfileKind::Race, "Laps 10"), "laps-10-2");
        assert_eq!(dir.free_id(ProfileKind::Track, "Standard"), "standard-2");
        assert_eq!(
            dir.free_id(ProfileKind::Track, "Ölring Süd"),
            "oelring-sued"
        );
        assert_eq!(dir.free_id(ProfileKind::Track, "!!!"), "track");
        assert_eq!(dir.free_id(ProfileKind::Race, ""), "race");
        // Names Windows keeps for devices get a number.
        assert_eq!(dir.free_id(ProfileKind::Track, "Con"), "con-2");
        assert_eq!(dir.free_id(ProfileKind::Race, "AUX"), "aux-2");
        let long = dir.free_id(ProfileKind::Race, &"a".repeat(80));
        assert_eq!(long.len(), 40);
        assert!(is_safe_id(&long));
    }

    #[test]
    fn folders_with_profiles_are_left_alone() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("races")).unwrap();
        let mut race = default_races().remove(0);
        race.id = "mine".to_owned();
        fs::write(root.path().join("races/mine.json"), race.to_json()).unwrap();
        let dir = ProfileDir::new(root.path());
        dir.create_defaults().unwrap();
        let profiles = dir.load();
        assert_eq!(profiles.races, [race]);
        assert_eq!(profiles.tracks.len(), 1);
    }
}
