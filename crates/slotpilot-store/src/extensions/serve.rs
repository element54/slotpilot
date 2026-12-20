//! Serving the files of a package.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::check::hex;
use super::error::ExtensionError;
use super::files::{FileKind, check_path, kind_of};
use super::listing::Extensions;
use crate::builtin_themes;
use crate::melodies::AudioType;
use crate::photos::ImageType;

/// A file of a package, ready to serve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageFile {
    pub kind: FileKind,
    /// Its content; an SVG image written again with only its harmless
    /// parts.
    pub bytes: Vec<u8>,
}

/// The bytes of a file to serve, if they fit its kind: at most its
/// largest size, beginning as its type does; an SVG image written again
/// with only its harmless parts.
fn served(kind: FileKind, mut bytes: Vec<u8>) -> Result<PackageFile, ExtensionError> {
    if bytes.len() as u64 > kind.max_bytes() {
        return Err(ExtensionError::UnknownFile);
    }
    let fits = match kind {
        FileKind::Font(font) => font.fits(&bytes),
        FileKind::Image(image) => ImageType::detect(&bytes) == Some(image),
        FileKind::Script | FileKind::Style => std::str::from_utf8(&bytes).is_ok(),
        FileKind::Sound(sound) => AudioType::detect(&bytes) == Some(sound),
        FileKind::Data => serde_json::from_slice::<Value>(&bytes).is_ok(),
        FileKind::Manifest | FileKind::Text => false,
    };
    if !fits {
        return Err(ExtensionError::UnknownFile);
    }
    if kind == FileKind::Image(ImageType::Svg) {
        bytes = crate::svg::sanitize(&bytes).map_err(|_| ExtensionError::UnknownFile)?;
    }
    Ok(PackageFile { kind, bytes })
}

/// The kind of a file a package may serve at `path` by
/// [`Extensions::package_file`]: a font or an image, by the path rules. A
/// plugin's other files are served by [`Extensions::plugin_file`].
fn servable(path: &str) -> Result<FileKind, ExtensionError> {
    check_path(path).map_err(|_| ExtensionError::UnknownFile)?;
    kind_of(path)
        .filter(|kind| matches!(kind, FileKind::Font(_) | FileKind::Image(_)))
        .ok_or(ExtensionError::UnknownFile)
}

/// The bytes of the file `path` of the package folder `root`, at most one
/// more than `max`: only if no part of the way is a link and it lies
/// inside the folder.
fn read_inside(root: &Path, path: &str, max: u64) -> Result<Vec<u8>, ExtensionError> {
    let mut file = root.to_path_buf();
    for part in path.split('/') {
        file.push(part);
        let metadata = file
            .symlink_metadata()
            .map_err(|_| ExtensionError::UnknownFile)?;
        if metadata.is_symlink() {
            return Err(ExtensionError::UnknownFile);
        }
    }
    let inside = fs::canonicalize(&file)
        .ok()
        .zip(fs::canonicalize(root).ok())
        .is_some_and(|(file, root)| file.starts_with(root));
    if !inside {
        return Err(ExtensionError::UnknownFile);
    }
    let mut bytes = Vec::new();
    File::open(&file)?.take(max + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

impl Extensions {
    /// The file `path` of the package `id` as it is at the version
    /// `checksum`
    /// ([`CheckedPackage::checksum`](super::CheckedPackage::checksum)), for
    /// serving a plugin's files: any file of a package without a problem that holds a plugin
    /// but its manifest and texts, only while its checksum is `checksum`
    /// (so an address names one version of the plugins' code, and one of
    /// an older version is no file), only if no part of the way is a link,
    /// it lies inside the package and its content is still the one
    /// checked. Whether a plugin of it runs is the caller's affair.
    pub fn plugin_file(
        &self,
        id: &str,
        checksum: &str,
        path: &str,
    ) -> Result<PackageFile, ExtensionError> {
        let root = self.package_folder(id)?;
        if !root.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err(ExtensionError::Unknown(id.to_owned()));
        }
        check_path(path).map_err(|_| ExtensionError::UnknownFile)?;
        let checked = self
            .inspect(id)
            .checked
            .filter(|checked| checked.manifest.has_plugins() && checked.checksum == checksum)
            .ok_or(ExtensionError::UnknownFile)?;
        let entry = checked
            .files
            .get(path)
            .filter(|entry| entry.kind.content_type().is_some())
            .ok_or(ExtensionError::UnknownFile)?;
        let bytes = read_inside(&root, path, entry.kind.max_bytes())?;
        if !hex(&Sha256::digest(&bytes)).starts_with(&entry.hash) {
            return Err(ExtensionError::UnknownFile);
        }
        served(entry.kind, bytes)
    }

    /// The font or image `path` of the package `id`, for serving: only of
    /// a package without a problem, only by the path rules, only if no
    /// part of the way is a link and it lies inside the package. A theme
    /// built into the program serves its files from there, by the same
    /// rules.
    pub fn package_file(&self, id: &str, path: &str) -> Result<PackageFile, ExtensionError> {
        if let Some(theme) = builtin_themes::builtin_theme(id) {
            let kind = servable(path)?;
            let checked = theme
                .checked
                .as_ref()
                .map_err(|_| ExtensionError::UnknownFile)?;
            let bytes = theme
                .source
                .files
                .get(path)
                .filter(|_| checked.files.contains_key(path))
                .ok_or(ExtensionError::UnknownFile)?;
            return served(kind, bytes.clone());
        }
        let root = self.package_folder(id)?;
        if !root.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err(ExtensionError::Unknown(id.to_owned()));
        }
        let kind = servable(path)?;
        let checked = self
            .inspect(id)
            .checked
            .ok_or(ExtensionError::UnknownFile)?;
        if !checked.files.contains_key(path) {
            return Err(ExtensionError::UnknownFile);
        }
        served(kind, read_inside(&root, path, kind.max_bytes())?)
    }
}
