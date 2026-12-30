//! Files written in full before they take their name, so that a crash
//! never leaves half a file: the bytes go to a hidden temporary file in the
//! same folder, which is synced to the disk and then renamed into place;
//! the folder is synced too where the system allows it, so the new name
//! survives a power cut as well.
//!
//! The temporary files start with a dot, which the backup leaves out; a
//! file whose write fails is removed. One that a crash or a power cut
//! leaves behind goes at a later start ([`crate::temporary_files`]), which
//! knows it by its name: [`temporary_prefix`] reads what is made here.
//!
//! [`rename`] is the rename every such file takes, and the store's other
//! renames that readers may meet: on Windows it waits for readers that
//! hold the file open.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use tempfile::NamedTempFile;

/// How the name of every temporary file ends.
const TEMPORARY_SUFFIX: &str = ".tmp";

/// How many random characters (ASCII letters and digits) stand before
/// [`TEMPORARY_SUFFIX`].
const RANDOM_CHARS: usize = 6;

/// The start of the name of the temporary file for the file `name`.
fn prefix_for(name: &str) -> String {
    format!(".{name}.")
}

/// The prefix of the temporary file `name`, if an [`AtomicFile`] could have
/// made it: what comes before its random characters and the ending. For a
/// file made for another one ([`AtomicFile::beside`]), [`target_of`] tells
/// which.
pub(crate) fn temporary_prefix(name: &str) -> Option<&str> {
    let rest = name.strip_suffix(TEMPORARY_SUFFIX)?;
    let (prefix, random) = rest.split_at_checked(rest.len().checked_sub(RANDOM_CHARS)?)?;
    let made = prefix.starts_with('.') && random.bytes().all(|b| b.is_ascii_alphanumeric());
    made.then_some(prefix)
}

/// The name of the file that a temporary file with this prefix was to
/// become.
pub(crate) fn target_of(prefix: &str) -> Option<&str> {
    let name = prefix.strip_prefix('.')?.strip_suffix('.')?;
    (!name.is_empty()).then_some(name)
}

/// Writes `bytes` to `path`, replacing a file there, all at once.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = AtomicFile::beside(path)?;
    file.write_all(bytes)?;
    file.commit(path)
}

/// Writes `bytes` to `path` all at once, but only if no file is there:
/// else fails with [`io::ErrorKind::AlreadyExists`].
pub fn write_atomic_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = AtomicFile::beside(path)?;
    file.write_all(bytes)?;
    file.commit_new(path).map_err(|error| error.error)
}

/// Writes `bytes` to the new file `path` (replacing one there) and syncs
/// it to the disk; for files in a hidden folder that takes its place by
/// a rename once all are written, after [`sync_tree`].
pub(crate) fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Syncs the names in `folder` and in every folder in it to the disk,
/// where the system can ([`sync_folder`]): before a folder written file by
/// file ([`write_synced`]) takes its place by a rename, so that the place
/// never holds the folder without its files after a power cut.
pub(crate) fn sync_tree(folder: &Path) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            sync_tree(&entry.path())?;
        }
    }
    sync_folder(folder);
    Ok(())
}

/// A file being written, under a hidden temporary name until
/// [`commit`](Self::commit) gives it its own; dropped before, it is
/// removed.
#[derive(Debug)]
pub struct AtomicFile {
    temp: NamedTempFile,
}

/// A [`AtomicFile::commit_new`] that failed, with the file to try again.
#[derive(Debug)]
pub struct CommitError {
    pub error: io::Error,
    pub file: AtomicFile,
}

impl AtomicFile {
    /// A new empty file in `folder` (made if missing), named `prefix`, some
    /// random characters and `.tmp`; `prefix` should start with a dot. It
    /// gets the permissions of any file the service writes.
    pub fn create_in(folder: &Path, prefix: &str) -> io::Result<AtomicFile> {
        AtomicFile::create(folder, prefix, false)
    }

    /// As [`create_in`](Self::create_in), but readable by its owner only
    /// (on Unix), e.g. for a backup with keys in it.
    pub fn create_private_in(folder: &Path, prefix: &str) -> io::Result<AtomicFile> {
        AtomicFile::create(folder, prefix, true)
    }

    fn create(folder: &Path, prefix: &str, private: bool) -> io::Result<AtomicFile> {
        fs::create_dir_all(folder)?;
        let mut builder = tempfile::Builder::new();
        builder
            .prefix(prefix)
            .rand_bytes(RANDOM_CHARS)
            .suffix(TEMPORARY_SUFFIX);
        // Readable like any file people write unless private, which a
        // temporary file is by default.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = if private { 0o600 } else { 0o666 };
            builder.permissions(fs::Permissions::from_mode(mode));
        }
        #[cfg(not(unix))]
        let _ = private;
        Ok(AtomicFile {
            temp: builder.tempfile_in(folder)?,
        })
    }

    /// A new empty file in the folder of `path` (made if missing), for
    /// writing to `path`: hidden and named after it.
    pub fn beside(path: &Path) -> io::Result<AtomicFile> {
        let name = path.file_name().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "the path has no file name")
        })?;
        AtomicFile::create_in(folder_of(path), &prefix_for(&name.to_string_lossy()))
    }

    pub fn file(&self) -> &File {
        self.temp.as_file()
    }

    pub fn file_mut(&mut self) -> &mut File {
        self.temp.as_file_mut()
    }

    /// Syncs the file and gives it the name `path`, replacing a file there,
    /// also one that readers have open ([`rename`]).
    pub fn commit(self, path: &Path) -> io::Result<()> {
        self.temp.as_file().sync_all()?;
        // Closed first, and no longer a temporary file (on Windows that
        // clears its temporary attribute), then renamed by `rename`, not by
        // tempfile's `persist`: on Windows that one cannot replace a file
        // a reader has open. A file that cannot take its name is removed.
        let temp = self
            .temp
            .into_temp_path()
            .keep()
            .map_err(|error| error.error)?;
        if let Err(error) = rename(&temp, path) {
            let _ = fs::remove_file(&temp);
            return Err(error);
        }
        sync_folder(folder_of(path));
        Ok(())
    }

    /// Syncs the file and gives it the name `path` if no file is there;
    /// else fails with [`io::ErrorKind::AlreadyExists`] and hands the file
    /// back.
    pub fn commit_new(self, path: &Path) -> Result<(), CommitError> {
        if let Err(error) = self.temp.as_file().sync_all() {
            return Err(CommitError { error, file: self });
        }
        match self.temp.persist_noclobber(path) {
            Ok(_) => {
                sync_folder(folder_of(path));
                Ok(())
            }
            Err(error) => Err(CommitError {
                error: error.error,
                file: AtomicFile { temp: error.file },
            }),
        }
    }
}

impl Write for AtomicFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.temp.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.temp.flush()
    }
}

/// Renames `from` to `to`, replacing a file there, as [`fs::rename`] does.
///
/// On Windows a name is not free while a reader holds the file (or, for a
/// folder, a file in it) open: the reader of a package checking its files,
/// or a file just removed, whose name stays until its last reader closes
/// it. The standard library replaces a file that readers opened as it does
/// (allowing it to be deleted), but Windows answers "access is denied" to
/// the rest, so the rename is tried again for a short while; readers close
/// their files within moments. Elsewhere a rename never waits for readers.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::time::{Duration, Instant};
        const PATIENCE: Duration = Duration::from_secs(2);
        let start = Instant::now();
        loop {
            match fs::rename(from, to) {
                Err(error)
                    if error.kind() == io::ErrorKind::PermissionDenied
                        && start.elapsed() < PATIENCE =>
                {
                    std::thread::sleep(Duration::from_millis(10));
                }
                done => return done,
            }
        }
    }
    #[cfg(not(windows))]
    fs::rename(from, to)
}

/// The folder `path` is in; the current one for a bare file name.
fn folder_of(path: &Path) -> &Path {
    path.parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// Syncs the names in `folder` to the disk, where the system can: on Unix.
/// The file is in place by then, so a folder that cannot be synced (some
/// file systems refuse) leaves it so.
pub(crate) fn sync_folder(folder: &Path) {
    #[cfg(unix)]
    if let Err(error) = File::open(folder).and_then(|folder| folder.sync_all()) {
        tracing::debug!("cannot sync the folder {}: {error}", folder.display());
    }
    #[cfg(not(unix))]
    let _ = folder;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn write_atomic_writes_a_new_file_and_leaves_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("list.json");
        write_atomic(&path, b"[1]").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"[1]");
        assert_eq!(names(dir.path()), ["list.json"]);
    }

    #[test]
    fn write_atomic_replaces_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("list.json");
        fs::write(&path, b"old and longer").unwrap();
        write_atomic(&path, b"new").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(names(dir.path()), ["list.json"]);
    }

    #[test]
    fn write_atomic_makes_missing_folders() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a/b/file.txt");
        write_atomic(&path, b"x").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"x");
    }

    #[test]
    fn write_atomic_new_keeps_a_file_there() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profile.json");
        write_atomic_new(&path, b"first").unwrap();
        let error = write_atomic_new(&path, b"second").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).unwrap(), b"first");
        assert_eq!(names(dir.path()), ["profile.json"]);
    }

    #[test]
    fn a_file_a_reader_has_open_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logo.png");
        fs::write(&path, b"old").unwrap();
        let mut reader = File::open(&path).unwrap();
        write_atomic(&path, b"new").unwrap();
        // The reader keeps what it opened; the name has the new file.
        let mut read = Vec::new();
        io::Read::read_to_end(&mut reader, &mut read).unwrap();
        assert_eq!(read, b"old");
        drop(reader);
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(names(dir.path()), ["logo.png"]);
    }

    #[test]
    fn a_file_that_cannot_take_its_name_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("taken");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("inside"), b"x").unwrap();
        // A folder that is not empty cannot be replaced by a file.
        assert!(write_atomic(&folder, b"new").is_err());
        assert_eq!(names(dir.path()), ["taken"]);
    }

    #[test]
    fn rename_moves_and_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("a");
        let to = dir.path().join("b");
        fs::write(&from, b"a").unwrap();
        fs::write(&to, b"b").unwrap();
        rename(&from, &to).unwrap();
        assert_eq!(fs::read(&to).unwrap(), b"a");
        assert_eq!(names(dir.path()), ["b"]);
        let missing = rename(&from, &to).unwrap_err();
        assert_eq!(missing.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn a_file_not_committed_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let mut file = AtomicFile::create_in(dir.path(), ".part-").unwrap();
        file.write_all(b"half").unwrap();
        let names_while = names(dir.path());
        assert_eq!(names_while.len(), 1);
        assert!(names_while[0].starts_with(".part-"), "{names_while:?}");
        assert!(names_while[0].ends_with(".tmp"), "{names_while:?}");
        drop(file);
        assert!(names(dir.path()).is_empty());
    }

    #[test]
    fn a_temporary_file_is_known_by_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let made = [
            AtomicFile::beside(&dir.path().join("a.b.json")).unwrap(),
            AtomicFile::create_in(dir.path(), ".upload-").unwrap(),
        ];
        let mut prefixes: Vec<String> = names(dir.path())
            .iter()
            .map(|name| temporary_prefix(name).expect(name).to_owned())
            .collect();
        prefixes.sort();
        assert_eq!(prefixes, [".a.b.json.", ".upload-"]);
        assert_eq!(target_of(".a.b.json."), Some("a.b.json"));
        assert_eq!(target_of(".upload-"), None);
        assert_eq!(target_of(".."), None);
        assert_eq!(target_of("."), None);
        drop(made);
        for other in [
            "",
            ".tmp",
            "notes.tmp",
            ".hidden",
            "7.png",
            "7.png.aB3dE6.tmp",
            ".7.png.tmp",
            ".7.png.aB3dE.tmp",
            ".7.png.aB3-E6.tmp",
            ".7.png.aB3dE6.TMP",
            ".7.png.aB3dE6.tmp.bak",
            ".7.png.aB3dE6",
            "ab3dE6.tmp",
            ".7.png.aB3d\u{e9}6.tmp",
            "\u{e9}aB3dE.tmp",
        ] {
            assert_eq!(temporary_prefix(other).and_then(target_of), None, "{other}");
        }
    }

    #[test]
    fn a_refused_commit_hands_the_file_back_for_another_name() {
        let dir = tempfile::tempdir().unwrap();
        let taken = dir.path().join("a.zip");
        fs::write(&taken, b"taken").unwrap();
        let mut file = AtomicFile::create_in(dir.path(), ".backup-").unwrap();
        file.write_all(b"zip").unwrap();
        let refused = file.commit_new(&taken).unwrap_err();
        assert_eq!(refused.error.kind(), io::ErrorKind::AlreadyExists);
        refused.file.commit_new(&dir.path().join("b.zip")).unwrap();
        assert_eq!(fs::read(&taken).unwrap(), b"taken");
        assert_eq!(fs::read(dir.path().join("b.zip")).unwrap(), b"zip");
        assert_eq!(names(dir.path()), ["a.zip", "b.zip"]);
    }

    #[cfg(unix)]
    #[test]
    fn files_get_the_permissions_of_ordinary_files() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.png");
        write_atomic(&path, b"x").unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_ne!(
            mode & 0o044,
            0,
            "readable by others like fs::write: {mode:o}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn private_files_are_for_their_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("backup.zip");
        AtomicFile::create_private_in(dir.path(), ".backup-")
            .unwrap()
            .commit(&path)
            .unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn a_tree_written_to_stay_holds_its_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a/b/file.txt");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        write_synced(&path, b"kept").unwrap();
        write_synced(&path, b"again").unwrap();
        sync_tree(dir.path()).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"again");
        assert_eq!(names(dir.path()), ["a"]);
        assert!(sync_tree(&dir.path().join("missing")).is_err());
    }

    #[test]
    fn a_path_without_a_file_name_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let error = write_atomic(&dir.path().join(".."), b"x").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }
}
