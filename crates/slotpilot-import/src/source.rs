//! The files a source consists of, from a folder, single files or a ZIP
//! archive.
//!
//! Only files a format asks for are kept, in a folder the caller provides,
//! under names of our own: a name from outside is compared, never used as a
//! path.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use zip::ZipArchive;
use zip::result::ZipError;

use crate::error::ImportError;
use crate::formats;

/// What a source may hold. The defaults leave room for decades of racing.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Bytes of one file, unpacked.
    pub file_bytes: u64,
    /// Bytes of all files kept, unpacked.
    pub total_bytes: u64,
    /// Files offered, kept or not.
    pub files: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            file_bytes: 512 * 1024 * 1024,
            total_bytes: 1024 * 1024 * 1024,
            files: 10_000,
        }
    }
}

/// Files of another program, ready to be read.
#[derive(Debug)]
pub struct Source {
    dir: PathBuf,
    limits: Limits,
    files: Vec<Stored>,
    bytes: u64,
    offered: usize,
    skins: u32,
}

#[derive(Debug)]
struct Stored {
    /// The folder it came from, only to tell copies apart.
    folder: String,
    /// In lower case.
    name: String,
    path: PathBuf,
}

/// How deep [`Source::add_folder`] goes.
const DEEPEST_FOLDER: usize = 8;

impl Source {
    /// A source that keeps its files in `dir`: an empty folder of its own,
    /// which the caller removes afterwards.
    pub fn new(dir: impl Into<PathBuf>, limits: Limits) -> Self {
        Self {
            dir: dir.into(),
            limits,
            files: Vec::new(),
            bytes: 0,
            offered: 0,
            skins: 0,
        }
    }

    /// Takes in a file if a format asks for one of its name; says whether
    /// it did. `name` may have folders before it, with `/` or `\`.
    pub fn add(&mut self, name: &str, data: impl Read) -> Result<bool, ImportError> {
        self.offered += 1;
        if self.offered > self.limits.files {
            return Err(ImportError::TooLarge {
                what: "number of files".to_owned(),
            });
        }
        let (folder, name) = split(name);
        if !formats::asks_for(&name) {
            self.skins = self
                .skins
                .saturating_add(u32::from(formats::is_skin(&name)));
            return Ok(false);
        }
        if self.path(&folder, &name).is_some() {
            return Err(ImportError::SeveralCopies);
        }
        let path = self.dir.join(format!("{:04}", self.files.len()));
        let mut file = File::create_new(&path)?;
        let room = self
            .limits
            .file_bytes
            .min(self.limits.total_bytes.saturating_sub(self.bytes));
        let written = io::copy(&mut data.take(room.saturating_add(1)), &mut file)?;
        file.flush()?;
        self.files.push(Stored { folder, name, path });
        self.bytes += written;
        if written > room {
            return Err(ImportError::TooLarge {
                what: self.files[self.files.len() - 1].name.clone(),
            });
        }
        Ok(true)
    }

    /// Takes in the files of a ZIP archive a format asks for. Archives in it
    /// are not opened.
    pub fn add_zip(&mut self, mut archive: impl Read + Seek) -> Result<(), ImportError> {
        self.check_directory(&mut archive)?;
        let mut archive = ZipArchive::new(archive).map_err(bad_archive)?;
        for index in 0..archive.len() {
            // Its data is only opened if a format asks for it, so others
            // may be packed in ways not known here.
            let name = match archive.name_for_index(index) {
                Some(Ok(name)) => name.into_owned(),
                _ => continue,
            };
            if name.ends_with(['/', '\\']) {
                continue;
            }
            if !formats::asks_for(&split(&name).1) {
                self.add(&name, io::empty())?;
                continue;
            }
            let entry = archive.by_index(index).map_err(bad_archive)?;
            if entry.is_symlink() {
                continue;
            }
            self.add(&name, entry).map_err(|error| match error {
                // Broken data in the archive shows while it is unpacked.
                ImportError::Io(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::InvalidData
                            | io::ErrorKind::InvalidInput
                            | io::ErrorKind::UnexpectedEof
                            | io::ErrorKind::Other
                    ) =>
                {
                    ImportError::BadArchive {
                        reason: error.to_string(),
                    }
                }
                error => error,
            })?;
        }
        Ok(())
    }

    /// Refuses an archive with a list of files too long to be taken into
    /// memory, before anything reads that list.
    fn check_directory(&self, archive: &mut (impl Read + Seek)) -> Result<(), ImportError> {
        const RECORD: usize = 22;
        let length = archive.seek(SeekFrom::End(0))?;
        let tail = length.min(RECORD as u64 + u64::from(u16::MAX));
        archive.seek(SeekFrom::Start(length - tail))?;
        let mut end = Vec::new();
        archive.take(tail).read_to_end(&mut end)?;
        let last = end
            .windows(RECORD)
            .rposition(|record| record.starts_with(b"PK\x05\x06"))
            .ok_or_else(|| ImportError::BadArchive {
                reason: "it has no list of files".to_owned(),
            })?;
        let files = u16::from_le_bytes([end[last + 10], end[last + 11]]);
        let size = u32::from_le_bytes([
            end[last + 12],
            end[last + 13],
            end[last + 14],
            end[last + 15],
        ]);
        // 65535 files and more, or a size beyond 4 GB, stand elsewhere.
        if usize::from(files) > self.limits.files || files == u16::MAX || size > 16 * 1024 * 1024 {
            return Err(ImportError::TooLarge {
                what: "number of files".to_owned(),
            });
        }
        archive.seek(SeekFrom::Start(0))?;
        Ok(())
    }

    /// Takes in the files of a folder on this computer and of those in it.
    /// Links are not followed.
    pub fn add_folder(&mut self, folder: &Path) -> Result<(), ImportError> {
        self.add_below(folder, "", 0)
    }

    fn add_below(&mut self, folder: &Path, label: &str, depth: usize) -> Result<(), ImportError> {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let name = format!("{label}{}", entry.file_name().to_string_lossy());
            if kind.is_dir() && depth < DEEPEST_FOLDER {
                self.add_below(&entry.path(), &format!("{name}/"), depth + 1)?;
            } else if kind.is_file() {
                self.add(&name, File::open(entry.path())?)?;
            }
        }
        Ok(())
    }

    /// The files by the folder they came from.
    pub(crate) fn folders(&self) -> BTreeMap<&str, Vec<&str>> {
        let mut folders: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for file in &self.files {
            folders.entry(&file.folder).or_default().push(&file.name);
        }
        folders
    }

    /// Where a file is kept. `name` in lower case.
    pub(crate) fn path(&self, folder: &str, name: &str) -> Option<&Path> {
        let is = |f: &&Stored| f.folder == folder && f.name == name;
        Some(&self.files.iter().find(is)?.path)
    }

    pub(crate) fn skins(&self) -> u32 {
        self.skins
    }
}

/// The folder and the name of a file, both in lower case, as text to
/// compare.
fn split(name: &str) -> (String, String) {
    let name = name.to_lowercase().replace('\\', "/");
    match name.rsplit_once('/') {
        Some((folder, name)) => (folder.to_owned(), name.to_owned()),
        None => (String::new(), name),
    }
}

fn bad_archive(error: ZipError) -> ImportError {
    ImportError::BadArchive {
        reason: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;

    fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in files {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn source(limits: Limits) -> (tempfile::TempDir, Source) {
        let dir = tempfile::tempdir().unwrap();
        let source = Source::new(dir.path(), limits);
        (dir, source)
    }

    fn stored(dir: &tempfile::TempDir) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn only_files_asked_for_are_kept_under_names_of_our_own() {
        let (dir, mut source) = source(Limits::default());
        let archive = zip(&[
            ("../../etc/Objects.DB", b"one"),
            ("C:\\Data\\OBJECTS.MB", b"two"),
            ("Skins/Blue.asz", b"three"),
            ("readme.txt", b"four"),
        ]);
        source.add_zip(Cursor::new(archive)).unwrap();
        assert_eq!(stored(&dir), ["0000", "0001"]);
        assert_eq!(source.skins(), 1);
        let path = source.path("../../etc", "objects.db").unwrap();
        assert_eq!(fs::read(path).unwrap(), b"one");
        assert!(path.starts_with(dir.path()));
        assert!(source.path("c:/data", "objects.mb").is_some());
    }

    #[test]
    fn sizes_and_numbers_are_limited() {
        let small = Limits {
            file_bytes: 10,
            total_bytes: 15,
            files: 4,
        };
        let big = |result| matches!(result, Err(ImportError::TooLarge { .. }));
        let (_dir, mut one) = source(small);
        assert!(one.add("a/Objects.DB", &[0; 10][..]).unwrap());
        assert!(big(one.add("b/Objects.DB", &[0; 6][..]).map(drop)));
        let (_dir, mut large) = source(small);
        // Packed far smaller than it is.
        let bomb = zip(&[("Objects.DB", &[0; 5_000_000])]);
        assert!(bomb.len() < 10_000);
        assert!(big(large.add_zip(Cursor::new(bomb))));
        let (_dir, mut many) = source(small);
        let archive = zip(&[("1", b""), ("2", b""), ("3", b""), ("4", b""), ("5", b"")]);
        assert!(big(many.add_zip(Cursor::new(archive))));
    }

    #[test]
    fn the_same_file_twice_is_refused() {
        let (_dir, mut source) = source(Limits::default());
        assert!(source.add("x/Objects.DB", &b"1"[..]).unwrap());
        assert!(matches!(
            source.add("X\\objects.db", &b"2"[..]),
            Err(ImportError::SeveralCopies)
        ));
    }

    #[test]
    fn a_damaged_archive_is_an_error_never_a_panic() {
        let good = zip(&[("Objects.DB", &[7; 3000]), ("b/EinzelRunden.DB", b"abc")]);
        for at in 0..good.len() {
            for change in [0x00, 0xff, good[at] ^ 0x01] {
                let mut bad = good.clone();
                bad[at] = change;
                let (_dir, mut source) = source(Limits::default());
                let _ = source.add_zip(Cursor::new(bad));
            }
            let (_dir, mut source) = source(Limits::default());
            assert!(source.add_zip(Cursor::new(&good[..at])).is_err());
        }
    }

    #[test]
    #[cfg(unix)]
    fn a_folder_is_read_without_following_links() {
        let (_dir, mut source) = source(Limits::default());
        let from = tempfile::tempdir().unwrap();
        fs::create_dir(from.path().join("Database")).unwrap();
        fs::write(from.path().join("Database/Objects.DB"), "x").unwrap();
        std::os::unix::fs::symlink("/etc/hostname", from.path().join("Objects.MB")).unwrap();
        source.add_folder(from.path()).unwrap();
        assert!(source.path("database", "objects.db").is_some());
        assert_eq!(source.folders().len(), 1);
    }
}
