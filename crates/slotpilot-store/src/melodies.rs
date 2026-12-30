//! Winner melodies: a sound file per driver in `<data dir>/melodies/` and
//! per saved team in `<data dir>/melodies/teams/`, named after the id with
//! the extension of its type, e.g. `7.mp3`. The race views play it instead
//! of the fanfare when the driver or team wins. Files are kept as uploaded
//! (MP3, Ogg or WAV, at most [`MAX_MELODY_BYTES`]), never converted; the
//! type is told by the first bytes, not by what the uploader claims.

use std::fmt;
use std::fs;
use std::io;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::atomic_file::write_atomic;
use crate::drivers::DriverId;
use crate::photos::{PhotoOwner, is_id};
use crate::teams::TeamId;
use crate::temporary_files::TemporaryFiles;

/// The largest melody accepted: 2 MiB.
pub const MAX_MELODY_BYTES: usize = 2 * 1024 * 1024;

/// The melody folder in the data folder.
pub const MELODIES_FOLDER: &str = "melodies";

/// The folder of the teams' melodies in the melody folder.
pub const TEAM_MELODIES_FOLDER: &str = "teams";

impl PhotoOwner for TeamId {
    fn photo_key(&self) -> String {
        self.0.to_string()
    }

    fn is_photo_key(key: &str) -> bool {
        is_id(key)
    }
}

/// The melodies of drivers (or, as [`TeamMelodies`], of teams) in a data
/// folder.
#[derive(Debug, Clone)]
pub struct Melodies<Id = DriverId> {
    folder: PathBuf,
    owner: PhantomData<fn(Id)>,
}

/// The teams' melodies in a data folder.
pub type TeamMelodies = Melodies<TeamId>;

/// The sound types accepted, told apart by their first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioType {
    Mp3,
    Ogg,
    Wav,
}

/// A melody read back, with its type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Melody {
    pub audio_type: AudioType,
    pub bytes: Vec<u8>,
}

/// Where a saved melody is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MelodyFile {
    pub audio_type: AudioType,
    pub path: PathBuf,
}

/// Why a melody was not saved.
#[derive(Debug)]
pub enum MelodyError {
    /// Not an MP3, Ogg or WAV file.
    UnsupportedType,
    /// Larger than [`MAX_MELODY_BYTES`].
    TooLarge,
    Io(io::Error),
}

impl AudioType {
    pub(crate) const ALL: [AudioType; 3] = [AudioType::Mp3, AudioType::Ogg, AudioType::Wav];

    /// The type of a sound file from its first bytes; `None` for anything
    /// other than MP3 (with an ID3 tag, or starting with an MPEG audio
    /// layer III frame), Ogg and WAV.
    pub fn detect(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"ID3") || is_mp3_frame(bytes) {
            Some(AudioType::Mp3)
        } else if bytes.starts_with(b"OggS") {
            Some(AudioType::Ogg)
        } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WAVE" {
            Some(AudioType::Wav)
        } else {
            None
        }
    }

    /// The MIME type, for the `Content-Type` header and files.
    pub fn content_type(self) -> &'static str {
        match self {
            AudioType::Mp3 => "audio/mpeg",
            AudioType::Ogg => "audio/ogg",
            AudioType::Wav => "audio/wav",
        }
    }

    /// The type of a MIME type as [`Self::content_type`] gives it.
    pub fn from_content_type(mime: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.content_type() == mime)
    }

    /// The file extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            AudioType::Mp3 => "mp3",
            AudioType::Ogg => "ogg",
            AudioType::Wav => "wav",
        }
    }
}

/// Whether `bytes` start with the header of an MPEG audio layer III frame:
/// eleven bits of frame sync, a known MPEG version and layer III.
fn is_mp3_frame(bytes: &[u8]) -> bool {
    match bytes {
        [0xff, second, ..] => {
            let sync = second & 0xe0 == 0xe0;
            let version_known = (second >> 3) & 0b11 != 0b01;
            let layer_three = (second >> 1) & 0b11 == 0b01;
            sync && version_known && layer_three
        }
        _ => false,
    }
}

/// The type of `bytes` if they may be stored as a melody.
pub fn check_melody(bytes: &[u8]) -> Result<AudioType, MelodyError> {
    if bytes.len() > MAX_MELODY_BYTES {
        return Err(MelodyError::TooLarge);
    }
    AudioType::detect(bytes).ok_or(MelodyError::UnsupportedType)
}

impl Melodies<DriverId> {
    /// The drivers' melodies in `<data_dir>/melodies/`. The folder is
    /// created when the first melody is saved.
    pub fn new(data_dir: &Path) -> Self {
        Melodies {
            folder: data_dir.join(MELODIES_FOLDER),
            owner: PhantomData,
        }
    }

    /// The teams' melodies, in the folder `teams/` of this one (so a
    /// backup of the melody folder holds them too).
    pub fn teams(&self) -> TeamMelodies {
        Melodies {
            folder: self.folder.join(TEAM_MELODIES_FOLDER),
            owner: PhantomData,
        }
    }
}

impl<Id: PhotoOwner> Melodies<Id> {
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Saves `bytes` as the melody of `owner`, as they are, replacing an
    /// older melody of any type. The file is written in full before it
    /// replaces the old one. Does not check that the owner exists.
    pub fn save(&self, owner: Id, bytes: &[u8]) -> Result<AudioType, MelodyError> {
        let audio_type = check_melody(bytes)?;
        write_atomic(&self.path(&owner, audio_type), bytes).map_err(MelodyError::Io)?;
        for other in AudioType::ALL.into_iter().filter(|&t| t != audio_type) {
            remove_if_present(&self.path(&owner, other)).map_err(MelodyError::Io)?;
        }
        Ok(audio_type)
    }

    /// Removes the melodies in the folder that were never written in full.
    pub(crate) fn remove_temporary(&self, files: &mut TemporaryFiles) {
        files.remove_in(&self.folder, &[], |name| {
            name.rsplit_once('.').is_some_and(|(key, extension)| {
                Id::is_photo_key(key) && AudioType::ALL.iter().any(|t| t.extension() == extension)
            })
        });
    }

    /// Where the melody of `owner` is, if there is one; after a crash
    /// while saving there may be two files, and the newer one counts.
    pub fn find(&self, owner: Id) -> io::Result<Option<MelodyFile>> {
        let mut newest: Option<(SystemTime, MelodyFile)> = None;
        for audio_type in AudioType::ALL {
            let path = self.path(&owner, audio_type);
            let modified = match fs::metadata(&path) {
                Ok(metadata) => metadata.modified()?,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            if newest.as_ref().is_none_or(|(time, _)| modified > *time) {
                newest = Some((modified, MelodyFile { audio_type, path }));
            }
        }
        Ok(newest.map(|(_, file)| file))
    }

    /// The melody of `owner`, if there is one.
    pub fn read(&self, owner: Id) -> io::Result<Option<Melody>> {
        let Some(file) = self.find(owner)? else {
            return Ok(None);
        };
        match fs::read(&file.path) {
            Ok(bytes) => Ok(Some(Melody {
                audio_type: file.audio_type,
                bytes,
            })),
            // Removed since `find`.
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Deletes the melody of `owner`. No melody is not an error.
    pub fn remove(&self, owner: Id) -> io::Result<()> {
        for audio_type in AudioType::ALL {
            remove_if_present(&self.path(&owner, audio_type))?;
        }
        Ok(())
    }

    fn path(&self, owner: &Id, audio_type: AudioType) -> PathBuf {
        self.folder
            .join(format!("{}.{}", owner.photo_key(), audio_type.extension()))
    }
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

impl fmt::Display for MelodyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MelodyError::UnsupportedType => write!(f, "a melody must be an MP3, Ogg or WAV file"),
            MelodyError::TooLarge => write!(
                f,
                "a melody must not be larger than {} MiB",
                MAX_MELODY_BYTES / 1024 / 1024
            ),
            MelodyError::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for MelodyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            MelodyError::Io(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The first bytes of each type: enough to count as one.
    pub(crate) const MP3: &[u8] = b"ID3\x04\0\0\0\0\0\x00";
    pub(crate) const OGG: &[u8] = b"OggS\0\x02\0\0\0\0\0\0\0\0";
    pub(crate) const WAV: &[u8] = b"RIFF\x24\0\0\0WAVEfmt ";

    fn files(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap())
            .filter(|entry| entry.file_type().unwrap().is_file())
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn sound_types_are_detected_from_their_first_bytes() {
        assert_eq!(AudioType::detect(MP3), Some(AudioType::Mp3));
        // MPEG-1 layer III without a tag, and MPEG-2 layer III.
        assert_eq!(AudioType::detect(b"\xff\xfb\x90\x64"), Some(AudioType::Mp3));
        assert_eq!(AudioType::detect(b"\xff\xf3\x90\x64"), Some(AudioType::Mp3));
        assert_eq!(AudioType::detect(OGG), Some(AudioType::Ogg));
        assert_eq!(AudioType::detect(WAV), Some(AudioType::Wav));
        // Layer II, an AAC stream (layer bits 00), a reserved version.
        assert_eq!(AudioType::detect(b"\xff\xfd\x90\x64"), None);
        assert_eq!(AudioType::detect(b"\xff\xf1\x50\x80"), None);
        assert_eq!(AudioType::detect(b"\xff\xeb\x90\x64"), None);
        // A RIFF file that is not WAV, e.g. a WebP image; a JPEG.
        assert_eq!(AudioType::detect(b"RIFF\x24\0\0\0WEBPVP8 "), None);
        assert_eq!(AudioType::detect(b"\xff\xd8\xff\xe0"), None);
        assert_eq!(AudioType::detect(b"<html><script>"), None);
        assert_eq!(AudioType::detect(b"\xff"), None);
        assert_eq!(AudioType::detect(b""), None);
    }

    #[test]
    fn types_name_their_mime_type_and_extension() {
        for (audio_type, mime, extension) in [
            (AudioType::Mp3, "audio/mpeg", "mp3"),
            (AudioType::Ogg, "audio/ogg", "ogg"),
            (AudioType::Wav, "audio/wav", "wav"),
        ] {
            assert_eq!(audio_type.content_type(), mime);
            assert_eq!(audio_type.extension(), extension);
            assert_eq!(AudioType::from_content_type(mime), Some(audio_type));
        }
        assert_eq!(AudioType::from_content_type("audio/flac"), None);
    }

    #[test]
    fn a_saved_melody_is_kept_as_it_is_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let melodies = Melodies::new(dir.path());
        assert_eq!(melodies.save(DriverId(3), OGG).unwrap(), AudioType::Ogg);
        assert_eq!(
            melodies.read(DriverId(3)).unwrap(),
            Some(Melody {
                audio_type: AudioType::Ogg,
                bytes: OGG.to_vec(),
            })
        );
        assert_eq!(
            melodies.find(DriverId(3)).unwrap().unwrap().path,
            dir.path().join("melodies").join("3.ogg")
        );
        assert_eq!(melodies.read(DriverId(4)).unwrap(), None);
    }

    #[test]
    fn a_new_melody_replaces_one_of_another_type() {
        let dir = tempfile::tempdir().unwrap();
        let melodies = Melodies::new(dir.path());
        melodies.save(DriverId(1), MP3).unwrap();
        melodies.save(DriverId(1), WAV).unwrap();
        assert_eq!(files(melodies.folder()), ["1.wav"]);
    }

    #[test]
    fn other_files_and_too_large_ones_are_refused_and_nothing_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let melodies = Melodies::new(dir.path());
        melodies.save(DriverId(1), MP3).unwrap();
        let result = melodies.save(DriverId(1), b"<svg/>");
        assert!(
            matches!(result, Err(MelodyError::UnsupportedType)),
            "{result:?}"
        );
        let mut big = MP3.to_vec();
        big.resize(MAX_MELODY_BYTES, 0);
        melodies.save(DriverId(2), &big).unwrap();
        big.push(0);
        let result = melodies.save(DriverId(3), &big);
        assert!(matches!(result, Err(MelodyError::TooLarge)), "{result:?}");
        assert_eq!(files(melodies.folder()), ["1.mp3", "2.mp3"]);
    }

    #[test]
    fn team_melodies_are_kept_apart_and_removed_alone() {
        let dir = tempfile::tempdir().unwrap();
        let drivers = Melodies::new(dir.path());
        let teams = drivers.teams();
        drivers.save(DriverId(1), MP3).unwrap();
        teams.save(TeamId(1), OGG).unwrap();
        assert_eq!(
            teams.find(TeamId(1)).unwrap().unwrap().path,
            dir.path().join("melodies").join("teams").join("1.ogg")
        );
        teams.remove(TeamId(1)).unwrap();
        teams.remove(TeamId(1)).unwrap();
        assert_eq!(teams.find(TeamId(1)).unwrap(), None);
        assert!(drivers.find(DriverId(1)).unwrap().is_some());
    }
}
