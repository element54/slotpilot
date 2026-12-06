//! The folder with the profile files: `tracks/` and `races/`, one JSON
//! file per profile.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use slotpilot_core::{
    FinishRule, PauseRules, RaceClockOnPause, RaceMode, RaceRules, RunningLapOnPause,
};

use crate::profile::{
    Grid, LaneProfile, PracticeSettings, ProfileError, QualifyingSettings, RaceProfile,
    TrackProfile,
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

impl ProfileDir {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Creates `tracks/` and `races/` with the default profiles, each only
    /// if it does not exist yet. Existing folders are never touched.
    pub fn create_defaults(&self) -> io::Result<()> {
        let tracks = self.root.join(TRACKS);
        if !tracks.exists() {
            let files = default_tracks()
                .into_iter()
                .map(|p| (p.id.clone(), p.to_json()));
            write_folder(&tracks, files)?;
        }
        let races = self.root.join(RACES);
        if !races.exists() {
            let files = default_races()
                .into_iter()
                .map(|p| (p.id.clone(), p.to_json()));
            write_folder(&races, files)?;
        }
        Ok(())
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
}

const TRACKS: &str = "tracks";
const RACES: &str = "races";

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
        if !is_json || !path.is_file() {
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

/// Creates `folder` and writes each `(id, json)` as `id.json`.
fn write_folder(folder: &Path, files: impl Iterator<Item = (String, String)>) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    for (id, json) in files {
        fs::write(folder.join(format!("{id}.json")), json)?;
    }
    Ok(())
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
    };
    vec![TrackProfile {
        id: "standard".to_owned(),
        name: "2 lanes".to_owned(),
        grid: Grid::PastLine,
        lanes: vec![lane("#3b82f6"), lane("#ef4444")],
    }]
}

/// The race profiles created on first start.
fn default_races() -> Vec<RaceProfile> {
    let race = |id: &str, name: &str, mode| RaceProfile {
        id: id.to_owned(),
        name: name.to_owned(),
        rules: RaceRules {
            mode,
            finish_rule: FinishRule::EachDriver,
            pause: PauseRules {
                running_lap: RunningLapOnPause::Continue,
                race_clock: RaceClockOnPause::Runs,
            },
        },
        practice: PracticeSettings::default(),
        qualifying: QualifyingSettings::default(),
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
    fn existing_folders_are_left_alone() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("races")).unwrap();
        let dir = ProfileDir::new(root.path());
        dir.create_defaults().unwrap();
        let profiles = dir.load();
        assert!(profiles.races.is_empty());
        assert_eq!(profiles.tracks.len(), 1);
    }
}
