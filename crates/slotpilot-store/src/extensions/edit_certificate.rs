//! Certificate designs made and changed through the service: a new design
//! from a name, the starter layout or a copy of another design of the data
//! folder ([`Extensions::create_certificate_design`]); the whole design at
//! once ([`Extensions::update_certificate_design`]); a file at a time, by
//! its path in the package ([`Extensions::put_certificate_file`],
//! [`Extensions::delete_certificate_file`]).
//!
//! It works as the theme editor ([`super::edit`]) and with its helpers:
//! every change holds the write lock, checks the package as it will be by
//! every rule before anything is written, writes new files by way of a
//! hidden folder of `extensions/` and removes the files no longer named
//! last, so the package keeps every rule at every moment.
//!
//! A file is put first and named by the design after
//! (`update_certificate_design`), since a design may name only files the
//! package has. A file put is kept until it is deleted or, once named, no
//! longer named by a change of the design.

use serde_json::Value;

use super::edit::{FIRST_VERSION, Files, check_name, font_type, no_longer_named, ready_file};
use super::{
    CertificateEntry, CheckedPackage, EXTENSION_API, ExtensionError, Extensions, FileKind, Invalid,
    Kind, Manifest, Reason, check_path, kind_of, write_lock,
};
use crate::certificate_file::{CertificateFile, starter_design};
use crate::photos::ImageType;

/// The id of a design whose name gives none.
const FALLBACK_ID: &str = "certificate";

/// What a certificate design becomes ([`Extensions::update_certificate_design`]):
/// its name and the whole design.
#[derive(Debug, Clone, PartialEq)]
pub struct CertificateChange {
    pub name: String,
    /// The design as a manifest's `certificate` holds it (page, paper,
    /// background, logo, fonts and fields), read by
    /// [`CertificateFile::from_value`]; what it refuses has its field as
    /// in the manifest (`certificate.fields[3].x`).
    pub design: Value,
}

impl Extensions {
    /// Makes a certificate design named `name` in the data folder: the
    /// starter layout ([`starter_design`]), or a copy of the design
    /// `copy_of` with its design, author, description, licence and files.
    /// Its id comes from the name as a theme's does ([`super::id_from_name`],
    /// `certificate` if the name gives none), told apart from those taken
    /// (`-2`, `-3`, …) and never reserved, also not the name of a design
    /// built into the UI. A design to copy that is not in the data folder
    /// (also a theme's id or a built-in design's name) is
    /// [`ExtensionError::Unknown`], one with a problem
    /// [`ExtensionError::Unusable`].
    pub fn create_certificate_design(
        &self,
        name: &str,
        copy_of: Option<&str>,
    ) -> Result<CertificateEntry, ExtensionError> {
        check_name(name)?;
        let _writing = write_lock();
        let (source, files): (Option<Manifest>, Files) = match copy_of {
            None => (None, Vec::new()),
            Some(id) => {
                let checked = self.own_design(id)?;
                (Some(checked.manifest), self.own_files(id)?)
            }
        };
        let id = self.free_id(name, Kind::Certificate, FALLBACK_ID);
        let manifest = Manifest {
            api: EXTENSION_API,
            kind: Kind::Certificate,
            id: id.clone(),
            name: name.to_owned(),
            version: FIRST_VERSION.to_owned(),
            author: source.as_ref().and_then(|m| m.author.clone()),
            description: source.as_ref().and_then(|m| m.description.clone()),
            license: source.as_ref().and_then(|m| m.license.clone()),
            theme: None,
            layout: None,
            certificate: Some(
                source
                    .and_then(|m| m.certificate)
                    .unwrap_or_else(starter_design),
            ),
            plugin: None,
        };
        self.add_package(&manifest, &files)?;
        Ok(self.certificate_entry(&id))
    }

    /// Replaces the name and the whole design of the certificate design
    /// `id` ([`CertificateChange`]); its version, author, description and
    /// licence stay. The files the design named before and names no longer
    /// are removed. A design against the rules, or naming a file the
    /// package does not have, is [`ExtensionError::Invalid`] with its field
    /// (`certificate.fields[3].x`, `name`).
    pub fn update_certificate_design(
        &self,
        id: &str,
        change: &CertificateChange,
    ) -> Result<CertificateEntry, ExtensionError> {
        check_name(&change.name)?;
        let design = CertificateFile::from_value(&change.design)?;
        let _writing = write_lock();
        let checked = self.own_design(id)?;
        let before = checked
            .manifest
            .certificate
            .as_ref()
            .map(CertificateFile::files)
            .unwrap_or_default();
        let removed = no_longer_named(&before, &design.files());
        let mut manifest = checked.manifest;
        manifest.name.clone_from(&change.name);
        manifest.certificate = Some(design);
        self.change_package(id, &manifest, &[], removed)?;
        Ok(self.certificate_entry(id))
    }

    /// Puts `bytes` into the certificate design `id` as the file `path`,
    /// replacing one there: an image (PNG, JPEG, WebP, SVG; an SVG with only
    /// its harmless parts) or a font (WOFF2, WOFF, TTF, OTF), told by its
    /// first bytes, which must fit the path's extension (`images/frame.svg`,
    /// `fonts/club-serif.woff2`), by the rules and limits of a package's
    /// files. The design is not changed: it names the file once it is
    /// there. What is refused is [`ExtensionError::Invalid`] naming the
    /// file.
    pub fn put_certificate_file(
        &self,
        id: &str,
        path: &str,
        bytes: &[u8],
    ) -> Result<CertificateEntry, ExtensionError> {
        let wanted = font_or_image(path)?;
        let found = font_type(bytes)
            .map(FileKind::Font)
            .or_else(|| ImageType::detect(bytes).map(FileKind::Image))
            .ok_or_else(|| {
                file_invalid(
                    Reason::TypeMismatch,
                    path,
                    "is neither an image (PNG, JPEG, WebP or SVG) nor a font (WOFF2, WOFF, TTF \
                     or OTF)",
                )
            })?;
        if found != wanted {
            return Err(file_invalid(
                Reason::TypeMismatch,
                path,
                "has content that does not fit its extension",
            )
            .into());
        }
        let bytes = ready_file(wanted, bytes, path)?;
        let _writing = write_lock();
        let checked = self.own_design(id)?;
        self.change_package(
            id,
            &checked.manifest,
            &[(path.to_owned(), &bytes)],
            Vec::new(),
        )?;
        Ok(self.certificate_entry(id))
    }

    /// Removes the file `path` (an image or a font) from the certificate
    /// design `id`. One the design still names is refused as
    /// [`Reason::MissingFile`] with the field that names it; a file that
    /// is not there changes nothing.
    pub fn delete_certificate_file(
        &self,
        id: &str,
        path: &str,
    ) -> Result<CertificateEntry, ExtensionError> {
        font_or_image(path)?;
        let _writing = write_lock();
        let checked = self.own_design(id)?;
        if !checked.files.contains_key(path) {
            return Ok(self.certificate_entry(id));
        }
        if let Some(used) = checked
            .manifest
            .certificate
            .as_ref()
            .map(CertificateFile::files)
            .unwrap_or_default()
            .into_iter()
            .find(|used| used.path == path)
        {
            return Err(Invalid::new(
                Reason::MissingFile,
                format!("{}: {path:?} is still named there", used.field),
            )
            .with_file(path)
            .with_field(used.field)
            .into());
        }
        self.change_package(id, &checked.manifest, &[], vec![path.to_owned()])?;
        Ok(self.certificate_entry(id))
    }

    /// The certificate design `id` in the data folder, checked.
    fn own_design(&self, id: &str) -> Result<CheckedPackage, ExtensionError> {
        self.own_package(id, Kind::Certificate)
    }

    /// The certificate design `id` as listed, after it was written.
    fn certificate_entry(&self, id: &str) -> CertificateEntry {
        CertificateEntry::of_package(self.look(id)).unwrap_or_else(|| CertificateEntry {
            id: id.to_owned(),
            name: id.to_owned(),
            version: None,
            problem: Some(Invalid::new(
                Reason::Unreadable,
                "the certificate design cannot be read",
            )),
            checked: None,
        })
    }
}

fn file_invalid(reason: Reason, path: &str, why: &str) -> Invalid {
    Invalid::new(reason, format!("{path:?}: {why}")).with_file(path)
}

/// The kind of the file `path` may be put or deleted: a path by the rules
/// of a package, of a font or an image (not the manifest, nor a text).
fn font_or_image(path: &str) -> Result<FileKind, Invalid> {
    check_path(path)?;
    match kind_of(path) {
        Some(kind @ (FileKind::Font(_) | FileKind::Image(_))) => Ok(kind),
        _ => Err(file_invalid(
            Reason::ForbiddenFile,
            path,
            "is no image (.png .jpg .jpeg .webp .svg) nor font (.woff2 .woff .ttf .otf)",
        )),
    }
}

#[cfg(test)]
mod tests;
