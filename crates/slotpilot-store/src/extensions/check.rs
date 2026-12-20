//! Where a package's files are read from, and the check of a package by
//! every rule.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufReader, Cursor, Read, Seek};
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::error::{Invalid, Reason};
use super::files::{
    FileKind, check_path, check_path_parts, check_unique, file_kind_in, forbidden_file,
    is_mac_leftover, path_error,
};
use super::manifest::Manifest;
use super::{
    MANIFEST_FILE, MAX_DATA_BYTES, MAX_FILES, MAX_IMAGE_BYTES, MAX_IMAGE_EDGE, MAX_MANIFEST_BYTES,
    MAX_UNPACKED_BYTES, is_reserved_id,
};
use crate::melodies::AudioType;
use crate::photos::ImageType;

/// A [`Read`] that can also [`Seek`].
pub trait ReadSeek: Read + Seek {}

impl<T: Read + Seek> ReadSeek for T {}

/// Where a package's files are read from, for [`check_package`].
pub trait PackageSource {
    /// Every file's path (parts separated by `/`) with its size, leftovers
    /// of macOS left out. Fails for links and for what is neither a file
    /// nor a folder.
    fn files(&self) -> Result<Vec<(String, u64)>, Invalid>;

    /// Opens the file at `path`, one of [`files`](Self::files).
    fn open(&self, path: &str) -> io::Result<Box<dyn ReadSeek + '_>>;
}

/// A package's folder.
#[derive(Debug, Clone)]
pub struct FolderSource {
    root: PathBuf,
}

impl FolderSource {
    pub fn new(root: &Path) -> FolderSource {
        FolderSource {
            root: root.to_path_buf(),
        }
    }

    fn walk(
        &self,
        folder: &Path,
        prefix: &str,
        out: &mut Vec<(String, u64)>,
    ) -> Result<(), Invalid> {
        let unreadable = |error: io::Error| {
            Invalid::new(
                Reason::Unreadable,
                format!("the package's folder cannot be read: {error}"),
            )
        };
        let mut entries = fs::read_dir(folder)
            .map_err(unreadable)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(unreadable)?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let path = format!("{prefix}{name}");
            if is_mac_leftover(&path) {
                continue;
            }
            let kind = entry.file_type().map_err(unreadable)?;
            if kind.is_symlink() {
                return Err(path_error(Reason::UnsafePath, &path, "is a link"));
            }
            if out.len() >= MAX_FILES && kind.is_file() {
                return Err(Invalid::new(
                    Reason::TooManyEntries,
                    format!("more than {MAX_FILES} files"),
                ));
            }
            if kind.is_dir() {
                check_path_parts(&path, false)?;
                self.walk(&entry.path(), &format!("{path}/"), out)?;
            } else if kind.is_file() {
                let size = entry.metadata().map_err(unreadable)?.len();
                out.push((path, size));
            } else {
                return Err(path_error(
                    Reason::ForbiddenFile,
                    &path,
                    "is neither a file nor a folder",
                ));
            }
        }
        Ok(())
    }
}

impl PackageSource for FolderSource {
    fn files(&self) -> Result<Vec<(String, u64)>, Invalid> {
        let mut out = Vec::new();
        self.walk(&self.root, "", &mut out)?;
        Ok(out)
    }

    fn open(&self, path: &str) -> io::Result<Box<dyn ReadSeek + '_>> {
        Ok(Box::new(File::open(self.root.join(path))?))
    }
}

/// A package held in memory: its files by path.
#[derive(Debug, Clone, Default)]
pub struct MemorySource {
    pub files: BTreeMap<String, Vec<u8>>,
}

impl PackageSource for MemorySource {
    fn files(&self) -> Result<Vec<(String, u64)>, Invalid> {
        Ok(self
            .files
            .iter()
            .filter(|(path, _)| !is_mac_leftover(path))
            .map(|(path, bytes)| (path.clone(), bytes.len() as u64))
            .collect())
    }

    fn open(&self, path: &str) -> io::Result<Box<dyn ReadSeek + '_>> {
        let bytes = self.files.get(path).ok_or(io::ErrorKind::NotFound)?;
        Ok(Box::new(Cursor::new(bytes.as_slice())))
    }
}

/// A file of a checked package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageEntry {
    pub kind: FileKind,
    pub size: u64,
    /// The start of the SHA-256 of its content, 16 hexadecimal digits:
    /// changes with the content, so it versions the file's address.
    pub hash: String,
}

/// A package that keeps every rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedPackage {
    pub manifest: Manifest,
    /// Its files by path.
    pub files: BTreeMap<String, PackageEntry>,
    /// All its files together.
    pub size_bytes: u64,
    /// The SHA-256 of what it holds, 64 hexadecimal digits: of each file
    /// by its path, in the order of the paths, its path, a zero byte, the
    /// SHA-256 of its content (hexadecimal) and a line break. The same
    /// files give the same checksum wherever the package comes from, and
    /// any change to a file, its name or the files there changes it.
    pub checksum: String,
}

/// The checksum of the files of a package by path, each with the SHA-256
/// of its content ([`CheckedPackage::checksum`]).
fn package_checksum<'a>(files: impl IntoIterator<Item = (&'a String, &'a String)>) -> String {
    let mut hasher = Sha256::new();
    for (path, sha256) in files {
        hasher.update(path.as_bytes());
        hasher.update([0]);
        hasher.update(sha256.as_bytes());
        hasher.update(b"\n");
    }
    hex(&hasher.finalize())
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn read_all(source: &dyn PackageSource, path: &str, limit: u64) -> Result<Vec<u8>, Invalid> {
    let unreadable = |error: io::Error| {
        path_error(
            Reason::Unreadable,
            path,
            &format!("cannot be read: {error}"),
        )
    };
    let mut bytes = Vec::new();
    source
        .open(path)
        .map_err(unreadable)?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    if bytes.len() as u64 > limit {
        return Err(path_error(
            Reason::FileTooLarge,
            path,
            &format!("is larger than {limit} bytes"),
        ));
    }
    Ok(bytes)
}

/// The first `count` bytes of the file (fewer if it is shorter).
fn read_head(source: &dyn PackageSource, path: &str, count: u64) -> Result<Vec<u8>, Invalid> {
    let unreadable = |error: io::Error| {
        path_error(
            Reason::Unreadable,
            path,
            &format!("cannot be read: {error}"),
        )
    };
    let mut head = Vec::new();
    source
        .open(path)
        .map_err(unreadable)?
        .take(count)
        .read_to_end(&mut head)
        .map_err(unreadable)?;
    Ok(head)
}

/// The SHA-256 of the file's content (at most `limit` bytes read), as 64
/// hexadecimal digits.
fn content_hash(source: &dyn PackageSource, path: &str, limit: u64) -> Result<String, Invalid> {
    let unreadable = |error: io::Error| {
        path_error(
            Reason::Unreadable,
            path,
            &format!("cannot be read: {error}"),
        )
    };
    let mut file = source.open(path).map_err(unreadable)?.take(limit);
    let mut hasher = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(unreadable)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

/// Checks that the file's content fits its kind.
pub(super) fn check_content(
    source: &dyn PackageSource,
    path: &str,
    kind: FileKind,
) -> Result<(), Invalid> {
    let mismatch = |why: &str| path_error(Reason::TypeMismatch, path, why);
    match kind {
        FileKind::Manifest => Ok(()),
        FileKind::Text | FileKind::Script | FileKind::Style => {
            let bytes = read_all(source, path, kind.max_bytes())?;
            std::str::from_utf8(&bytes)
                .map(|_| ())
                .map_err(|_| mismatch("is no UTF-8 text"))
        }
        FileKind::Data => {
            let bytes = read_all(source, path, MAX_DATA_BYTES)?;
            serde_json::from_slice::<Value>(&bytes)
                .map(|_| ())
                .map_err(|_| mismatch("is no JSON in UTF-8"))
        }
        FileKind::Sound(sound) => {
            if AudioType::detect(&read_head(source, path, 16)?) == Some(sound) {
                Ok(())
            } else {
                Err(mismatch("does not begin like a sound of its type"))
            }
        }
        FileKind::Image(ImageType::Svg) => {
            let bytes = read_all(source, path, MAX_IMAGE_BYTES)?;
            if ImageType::detect(&bytes) != Some(ImageType::Svg) {
                return Err(mismatch("is no SVG image"));
            }
            crate::svg::sanitize(&bytes)
                .map(|_| ())
                .map_err(|error| mismatch(&error.to_string()))
        }
        FileKind::Font(font) => {
            if font.fits(&read_head(source, path, 4)?) {
                Ok(())
            } else {
                Err(mismatch("does not begin like a font of its type"))
            }
        }
        FileKind::Image(image) => {
            let unreadable = |error: io::Error| {
                path_error(
                    Reason::Unreadable,
                    path,
                    &format!("cannot be read: {error}"),
                )
            };
            if ImageType::detect(&read_head(source, path, 16)?) != Some(image) {
                return Err(mismatch("does not begin like an image of its type"));
            }
            let file = source.open(path).map_err(unreadable)?;
            let format = match image {
                ImageType::Png => image::ImageFormat::Png,
                ImageType::Jpeg => image::ImageFormat::Jpeg,
                ImageType::Webp => image::ImageFormat::WebP,
                ImageType::Svg => unreachable!("handled above"),
            };
            let (width, height) = image::ImageReader::with_format(BufReader::new(file), format)
                .into_dimensions()
                .map_err(|_| mismatch("has no readable image header"))?;
            if width.max(height) > MAX_IMAGE_EDGE {
                return Err(path_error(
                    Reason::ImageTooLarge,
                    path,
                    &format!("is {width} × {height} pixels, more than {MAX_IMAGE_EDGE} a side"),
                ));
            }
            Ok(())
        }
    }
}

/// Checks a package by every rule (see the module): its files, its
/// manifest, and that the files the manifest names are there and of their
/// kind. `folder` is the name of the package's folder, which the id must
/// equal; `reserved_allowed` lets a package built into the program have a
/// reserved id.
pub fn check_package(
    source: &dyn PackageSource,
    folder: Option<&str>,
    reserved_allowed: bool,
) -> Result<CheckedPackage, Invalid> {
    let files = source.files()?;
    if files.len() > MAX_FILES {
        return Err(Invalid::new(
            Reason::TooManyEntries,
            format!("more than {MAX_FILES} files"),
        ));
    }
    let size_bytes: u64 = files.iter().map(|(_, size)| size).sum();
    if size_bytes > MAX_UNPACKED_BYTES {
        return Err(Invalid::new(
            Reason::UnpackedTooLarge,
            format!(
                "more than {} MiB of files",
                MAX_UNPACKED_BYTES / 1024 / 1024
            ),
        ));
    }
    for (path, _) in &files {
        check_path(path)?;
    }
    check_unique(files.iter().map(|(path, _)| path.as_str()))?;

    if !files.iter().any(|(path, _)| path == MANIFEST_FILE) {
        return Err(Invalid::new(
            Reason::NoManifest,
            format!("the package has no {MANIFEST_FILE} at its top"),
        ));
    }
    let text = read_all(source, MANIFEST_FILE, MAX_MANIFEST_BYTES)?;
    let text = String::from_utf8(text).map_err(|_| {
        Invalid::new(
            Reason::BadManifest,
            format!("{MANIFEST_FILE} is no UTF-8 text"),
        )
    })?;
    let manifest = Manifest::from_json(&text)?;
    if let Some(folder) = folder
        && folder != manifest.id
    {
        return Err(Invalid::new(
            Reason::IdMismatch,
            format!(
                "the id {:?} is not the folder's name {folder:?}",
                manifest.id
            ),
        )
        .with_field("id"));
    }
    if !reserved_allowed && is_reserved_id(&manifest.id) {
        return Err(Invalid::new(
            Reason::ReservedId,
            format!("the id {:?} is reserved for SlotPilot", manifest.id),
        )
        .with_field("id"));
    }

    let mut entries = BTreeMap::new();
    let mut sums = BTreeMap::new();
    for (path, size) in &files {
        let kind = file_kind_in(manifest.has_plugins(), path)
            .ok_or_else(|| forbidden_file(path, manifest.has_plugins()))?;
        if *size > kind.max_bytes() {
            return Err(path_error(
                Reason::FileTooLarge,
                path,
                &format!("is larger than {} bytes", kind.max_bytes()),
            ));
        }
        check_content(source, path, kind)?;
        let sha256 = content_hash(source, path, kind.max_bytes())?;
        entries.insert(
            path.clone(),
            PackageEntry {
                kind,
                size: *size,
                hash: sha256[..16].to_owned(),
            },
        );
        sums.insert(path.clone(), sha256);
    }
    // Whether each is a font or an image as its place wants was checked
    // with the manifest, by its extension; its content, with the files.
    for used in manifest.files() {
        if !entries.contains_key(&used.path) {
            return Err(Invalid::new(
                Reason::MissingFile,
                format!("{}: {:?} is not in the package", used.field, used.path),
            )
            .with_file(used.path)
            .with_field(used.field));
        }
    }
    Ok(CheckedPackage {
        manifest,
        files: entries,
        size_bytes,
        checksum: package_checksum(&sums),
    })
}
