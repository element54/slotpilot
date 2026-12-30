//! What writes cut off left behind: a crash or a power cut between the
//! first byte of an [`AtomicFile`](crate::AtomicFile) and its rename leaves
//! the hidden temporary file in the data folder. It does no harm, but
//! nobody would clear it away: the start of the service does.
//!
//! Only what the service itself made goes, with certainty: a regular file
//! in a folder the service writes to, whose name is that of a temporary
//! file for a file that belongs in that very folder (or begins with a
//! prefix used there), and that nobody has written to for [`LEFT_FOR`].
//! Links are neither removed nor followed, and no folder is looked through
//! that the service does not know.
//!
//! The hidden *folders* of backups, restores, default profiles and
//! extension packages have their own clean-up, beside what makes them.

use std::fs::{self, Metadata};
use std::io;
use std::path::{Component, Path};
use std::time::Duration;

use crate::atomic_file::{target_of, temporary_prefix};
use crate::auto_backup::{AUTO_BACKUP_PREFIX, UPDATE_BACKUP_PREFIX, partial_prefix};
use crate::backup::{APPLYING_FILE, BACKUP_PREFIX, BACKUPS_FOLDER};
use crate::extensions::Extensions;
use crate::melodies::Melodies;
use crate::photos::Photos;
use crate::profile_dir::ProfileDir;

/// How long nobody must have written to a temporary file before it is taken
/// for one left behind. Long, since a second service may work in the same
/// data folder (on another port), and a voice downloaded over a slow line
/// takes its time.
pub const LEFT_FOR: Duration = Duration::from_secs(24 * 60 * 60);

/// Removes temporary files left behind in a data folder, folder by folder,
/// and counts them.
#[derive(Debug)]
pub struct TemporaryFiles<'a> {
    data_dir: &'a Path,
    removed: usize,
}

impl<'a> TemporaryFiles<'a> {
    pub fn in_data_dir(data_dir: &'a Path) -> Self {
        TemporaryFiles {
            data_dir,
            removed: 0,
        }
    }

    /// How many were removed so far.
    pub fn removed(&self) -> usize {
        self.removed
    }

    /// Removes those left behind in `folder`, a folder in the data folder
    /// or that itself, but none in folders within: temporary files for a
    /// file whose name `belongs` there, and those that begin with one of
    /// `prefixes`.
    pub fn remove_in(&mut self, folder: &Path, prefixes: &[&str], belongs: impl Fn(&str) -> bool) {
        if !self.is_own_folder(folder) {
            return;
        }
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    tracing::warn!("cannot look into {}: {error}", folder.display());
                }
                return;
            }
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let ours = name
                .to_str()
                .and_then(temporary_prefix)
                .is_some_and(|prefix| {
                    prefixes.contains(&prefix) || target_of(prefix).is_some_and(&belongs)
                });
            // Asked only of the few with such a name, and of a link itself.
            if !ours || !entry.metadata().is_ok_and(|metadata| is_left(&metadata)) {
                continue;
            }
            match fs::remove_file(entry.path()) {
                Ok(()) => self.removed += 1,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => {
                    tracing::warn!("cannot remove {}: {error}", entry.path().display());
                }
            }
        }
    }

    /// Whether `folder` is there and lies in the data folder with no link
    /// on the way (the data folder itself may be one).
    fn is_own_folder(&self, folder: &Path) -> bool {
        let Ok(below) = folder.strip_prefix(self.data_dir) else {
            return false;
        };
        let mut path = self.data_dir.to_path_buf();
        below.components().all(|component| {
            path.push(component);
            matches!(component, Component::Normal(_))
                && path
                    .symlink_metadata()
                    .is_ok_and(|metadata| metadata.is_dir())
        })
    }
}

/// At the start, once what was cut off is completed (a restore, the replace
/// of an extension, the files of a series package): removes the temporary
/// files left behind where the store writes in `data_dir`; returns how
/// many. One that cannot be removed only takes room: said in the log.
pub fn remove_temporary_files(data_dir: &Path) -> usize {
    let mut files = TemporaryFiles::in_data_dir(data_dir);
    files.remove_in(data_dir, &[], |name| name == APPLYING_FILE);
    ProfileDir::new(data_dir).remove_temporary(&mut files);
    Photos::track_logos(data_dir).remove_temporary(&mut files);
    let photos = Photos::new(data_dir);
    photos.remove_temporary(&mut files);
    Photos::print_logo(data_dir).remove_temporary(&mut files);
    photos.cars().remove_temporary(&mut files);
    photos.slides().remove_temporary(&mut files);
    photos.signups().remove_temporary(&mut files);
    photos.foreign_tracks().remove_temporary(&mut files);
    let melodies = Melodies::new(data_dir);
    melodies.remove_temporary(&mut files);
    melodies.teams().remove_temporary(&mut files);
    Extensions::new(data_dir).remove_temporary(&mut files);
    files.remove_in(
        &data_dir.join(BACKUPS_FOLDER),
        &[
            BACKUP_PREFIX,
            &partial_prefix(AUTO_BACKUP_PREFIX),
            &partial_prefix(UPDATE_BACKUP_PREFIX),
        ],
        |_| false,
    );
    files.removed()
}

/// Whether this is a file (no link, no folder) that nobody has written to
/// for [`LEFT_FOR`]. One from the future, by a clock that was ahead, is not.
fn is_left(metadata: &Metadata) -> bool {
    metadata.is_file()
        && metadata
            .modified()
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age >= LEFT_FOR)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs::File;
    use std::path::PathBuf;
    use std::time::SystemTime;

    use super::*;
    use crate::photos::tests::png;
    use crate::series_package::finish_pending_files;
    use crate::{AtomicFile, Database};

    const UUID: &str = "2f1e7c1a-5b0e-4c57-9d0a-3f6f2f9b8a11";

    /// Lets nobody have written to `path` for `age`.
    fn age(path: &Path, age: Duration) {
        File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(SystemTime::now() - age)
            .unwrap();
    }

    /// The file `name` in `dir`, last written to two days ago.
    fn old(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"").unwrap();
        age(&path, 2 * LEFT_FOR);
        path
    }

    /// Every file and folder in `dir`, by its path there.
    fn all(dir: &Path) -> BTreeSet<String> {
        fn add(dir: &Path, below: &str, to: &mut BTreeSet<String>) {
            for entry in fs::read_dir(dir).unwrap() {
                let entry = entry.unwrap();
                let name = format!("{below}{}", entry.file_name().to_string_lossy());
                if entry.file_type().unwrap().is_dir() {
                    add(&entry.path(), &format!("{name}/"), to);
                }
                to.insert(name);
            }
        }
        let mut names = BTreeSet::new();
        add(dir, "", &mut names);
        names
    }

    #[test]
    fn those_left_behind_go_from_every_folder() {
        let data = tempfile::tempdir().unwrap();
        let dir = data.path();
        let names = [
            "..restoring.json.aB3dE6.tmp",
            "tracks/.standard.json.aB3dE6.tmp",
            "tracks/.my track.logo.png.aB3dE6.tmp",
            "races/.laps-20.json.aB3dE6.tmp",
            "photos/.7.jpg.aB3dE6.tmp",
            "photos/.print-logo.svg.aB3dE6.tmp",
            "photos/cars/.12.webp.aB3dE6.tmp",
            "photos/slides/.1.png.aB3dE6.tmp",
            "photos/signups/.3.png.aB3dE6.tmp",
            "photos/signups/.3.car.png.aB3dE6.tmp",
            &format!("photos/tracks/.{UUID}.png.aB3dE6.tmp"),
            "melodies/.7.mp3.aB3dE6.tmp",
            "melodies/teams/.2.ogg.aB3dE6.tmp",
            "extensions/..replacing-club.aB3dE6.tmp",
            "backups/.backup-aB3dE6.tmp",
            "backups/.slotpilot-auto-aB3dE6.tmp",
            "backups/.slotpilot-before-update-aB3dE6.tmp",
        ];
        for name in names {
            old(dir, name);
        }
        assert_eq!(remove_temporary_files(dir), names.len());
        let files: Vec<_> = all(dir)
            .into_iter()
            .filter(|name| dir.join(name).is_file())
            .collect();
        assert!(files.is_empty(), "{files:?}");
        assert_eq!(remove_temporary_files(dir), 0);
    }

    #[test]
    fn whatever_else_there_is_stays() {
        let data = tempfile::tempdir().unwrap();
        let dir = data.path();
        for name in [
            // Files of a user, in and beside the folders.
            "notes.tmp",
            ".hidden",
            ".notes.txt.aB3dE6.tmp",
            "tracks/standard.json",
            "tracks/standard.json.tmp",
            "tracks/.standard.json.tmp",
            "tracks/.standard.json.swp",
            "tracks/.standard.json.aB3dE.tmp",
            "tracks/.standard.txt.aB3dE6.tmp",
            "photos/.holiday.png.aB3dE6.tmp",
            "photos/.7.gif.aB3dE6.tmp",
            "photos/.007.png.aB3dE6.tmp",
            "photos/.7.png",
            "photos/7.png",
            "photos/print-logo.png",
            "melodies/.song.mp3.aB3dE6.tmp",
            "backups/.mine-aB3dE6.tmp",
            "backups/slotpilot-auto-20261214T030000Z.zip.tmp",
            // Of one folder in another.
            ".7.png.aB3dE6.tmp",
            "tracks/.7.png.aB3dE6.tmp",
            "photos/.7.mp3.aB3dE6.tmp",
            "photos/cars/.print-logo.png.aB3dE6.tmp",
            "backups/.7.png.aB3dE6.tmp",
            // In folders that are not the service's, or have their own
            // clean-up.
            "photos/2025/.7.png.aB3dE6.tmp",
            "mine/.7.png.aB3dE6.tmp",
            "extensions/club/.7.png.aB3dE6.tmp",
            "extensions/.incoming-aB3dE6/.file-aB3dE6.tmp",
            "tray/.settings.json.aB3dE6.tmp",
            "logs/.7.png.aB3dE6.tmp",
            // The database and what belongs to it.
            "slotpilot.db",
            "slotpilot.db-journal",
        ] {
            old(dir, name);
        }
        // A folder with such a name.
        fs::create_dir(dir.join("photos/.8.png.aB3dE6.tmp")).unwrap();
        let before = all(dir);
        assert_eq!(remove_temporary_files(dir), 0);
        assert_eq!(all(dir), before);
    }

    #[test]
    fn one_that_may_still_be_written_stays() {
        let data = tempfile::tempdir().unwrap();
        let dir = data.path();
        // By another service in the same data folder.
        let writing = AtomicFile::beside(&dir.join("photos/7.png")).unwrap();
        let slow = old(dir, "photos/.8.png.aB3dE6.tmp");
        age(&slow, LEFT_FOR - Duration::from_secs(60));
        // By a clock that was ahead: its age is not known.
        let ahead = old(dir, "photos/.9.png.aB3dE6.tmp");
        File::options()
            .write(true)
            .open(&ahead)
            .unwrap()
            .set_modified(SystemTime::now() + 2 * LEFT_FOR)
            .unwrap();
        old(dir, "photos/.10.png.aB3dE6.tmp");
        assert_eq!(remove_temporary_files(dir), 1);
        assert_eq!(all(&dir.join("photos")).len(), 3);
        writing.commit(&dir.join("photos/7.png")).unwrap();
        assert!(dir.join("photos/7.png").is_file());
    }

    #[test]
    fn a_data_folder_without_any_or_not_there_is_fine() {
        let data = tempfile::tempdir().unwrap();
        assert_eq!(remove_temporary_files(data.path()), 0);
        assert_eq!(remove_temporary_files(&data.path().join("missing")), 0);
        assert!(all(data.path()).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn links_are_neither_removed_nor_followed() {
        use std::os::unix::fs::symlink;
        let data = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let dir = data.path();
        let theirs = old(elsewhere.path(), ".7.png.aB3dE6.tmp");
        let in_cars = old(elsewhere.path(), "cars/.7.png.aB3dE6.tmp");
        // The whole folder is a link, so are the folders within it.
        symlink(elsewhere.path(), dir.join("photos")).unwrap();
        // A folder within one is.
        fs::create_dir(dir.join("melodies")).unwrap();
        let songs = tempfile::tempdir().unwrap();
        let song = old(songs.path(), ".7.mp3.aB3dE6.tmp");
        symlink(songs.path(), dir.join("melodies/teams")).unwrap();
        // A file is, to one that is old.
        let link = dir.join("melodies/.8.mp3.aB3dE6.tmp");
        symlink(&song, &link).unwrap();
        assert_eq!(remove_temporary_files(dir), 0);
        for path in [&theirs, &in_cars, &song] {
            assert!(path.is_file(), "{}", path.display());
        }
        assert!(link.symlink_metadata().is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn a_data_folder_that_is_a_link_is_cleared_all_the_same() {
        let data = tempfile::tempdir().unwrap();
        let real = data.path().join("real");
        old(&real, "photos/.7.png.aB3dE6.tmp");
        let link = data.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(remove_temporary_files(&link), 1);
    }

    #[cfg(unix)]
    #[test]
    fn one_that_cannot_be_removed_stops_nothing() {
        use std::os::unix::fs::PermissionsExt;
        let data = tempfile::tempdir().unwrap();
        let dir = data.path();
        let kept = old(dir, "photos/.7.png.aB3dE6.tmp");
        old(dir, "melodies/.7.mp3.aB3dE6.tmp");
        let mode = |mode| {
            fs::set_permissions(dir.join("photos"), fs::Permissions::from_mode(mode)).unwrap();
        };
        mode(0o500);
        // The administrator (root) may remove it anyway.
        let refused = File::create(dir.join("photos/probe")).is_err();
        let removed = remove_temporary_files(dir);
        mode(0o700);
        assert_eq!(removed, if refused { 1 } else { 2 });
        assert_eq!(kept.exists(), refused);
    }

    /// Removing them first takes nothing that completing the files of a
    /// series package needs, and leaves nothing of its own to do after.
    #[test]
    fn the_files_of_a_series_package_still_get_to_their_place() {
        let data = tempfile::tempdir().unwrap();
        let dir = data.path();
        let db = Database::open(&dir.join(crate::db::FILE_NAME)).unwrap();
        let staged = dir.join(".series-package-files");
        fs::create_dir(&staged).unwrap();
        fs::write(staged.join("0"), png()).unwrap();
        age(&staged.join("0"), 2 * LEFT_FOR);
        db.conn()
            .execute(
                "INSERT INTO pending_files (kind, owner, file) VALUES ('driver_photo', '7', '0')",
                [],
            )
            .unwrap();
        old(dir, "photos/.7.png.aB3dE6.tmp");
        assert_eq!(remove_temporary_files(dir), 1);
        assert_eq!(finish_pending_files(&db, &ProfileDir::new(dir)).unwrap(), 1);
        assert_eq!(fs::read(dir.join("photos/7.png")).unwrap(), png());
    }

    #[test]
    fn an_extension_cut_off_while_it_was_replaced_is_still_put_back() {
        let data = tempfile::tempdir().unwrap();
        let dir = data.path();
        old(dir, "extensions/.replacing-club");
        fs::write(dir.join("extensions/.replacing-club"), ".old-club-aB3dE6").unwrap();
        age(&dir.join("extensions/.replacing-club"), 2 * LEFT_FOR);
        old(dir, "extensions/.old-club-aB3dE6/extension.json");
        old(dir, "extensions/..replacing-club.aB3dE6.tmp");
        assert_eq!(remove_temporary_files(dir), 1);
        let left = Extensions::new(dir).remove_left_behind();
        assert_eq!(left.restored, ["club"]);
        assert!(dir.join("extensions/club/extension.json").is_file());
    }

    #[test]
    fn a_restore_cut_off_is_still_completed() {
        let data = tempfile::tempdir().unwrap();
        let dir = data.path();
        old(dir, "races/old.json");
        old(dir, ".restore-aB3dE6/races/new.json");
        // It came along in the folder moved in.
        old(dir, ".restore-aB3dE6/races/.new.json.aB3dE6.tmp");
        fs::create_dir(dir.join(".restore-old-aB3dE6")).unwrap();
        old(dir, ".restoring.json");
        fs::write(
            dir.join(".restoring.json"),
            r#"{"staged": ".restore-aB3dE6", "old": ".restore-old-aB3dE6",
                "names": ["races"], "staged_has": ["races"]}"#,
        )
        .unwrap();
        age(&dir.join(".restoring.json"), 2 * LEFT_FOR);
        old(dir, "..restoring.json.aB3dE6.tmp");
        // Nothing the restore needs goes, even before it is completed.
        assert_eq!(remove_temporary_files(dir), 1);
        assert!(crate::recover_restore(dir).unwrap().completed);
        assert_eq!(remove_temporary_files(dir), 1);
        let left: Vec<_> = all(dir).into_iter().collect();
        assert_eq!(left, ["races", "races/new.json"]);
    }
}
