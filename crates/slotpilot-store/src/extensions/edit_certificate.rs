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
//! A design goes into a new package of its own or one already there
//! ([`PackageTarget`]), and only designs of such packages, made here, are
//! changed: one of an uploaded package can be copied.
//!
//! A file is put first and named by the design after
//! (`update_certificate_design`), since a design may name only files the
//! package has. A file put is kept until it is deleted or, once named, no
//! longer named by a change of the design.

use serde_json::Value;

use super::edit::{
    Files, NewPart, PackageTarget, check_name, font_type, no_longer_named, paths, ready_file,
    refuse_named_by_others,
};
use super::{
    CertificateEntry, ExtensionError, Extensions, FileKind, Invalid, Kind, Manifest, Reason,
    check_path, kind_of, write_lock,
};
use crate::certificate_file::{CertificateFile, starter_design};
use crate::db::Database;
use crate::photos::ImageType;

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
    /// Makes a certificate design named `name` in the data folder, where
    /// `target` says ([`PackageTarget`]): the starter layout
    /// ([`starter_design`]), or a copy of the design `copy_of` with its
    /// design, its package's author, description and licence (for a new
    /// package) and the files it names. A new package's id comes from its
    /// name as a theme's does ([`super::id_from_name`], `certificate` if
    /// the name gives none), told apart from those taken (`-2`, `-3`, …)
    /// and never reserved; the design's id within the package from its own
    /// name, told apart from the package's other parts. A design to copy
    /// that is not in the data folder (also a theme's id or a built-in
    /// design's name) is [`ExtensionError::Unknown`], one with a problem
    /// [`ExtensionError::Unusable`]; any design may be copied, also one of
    /// an uploaded package.
    pub fn create_certificate_design(
        &self,
        db: &Database,
        name: &str,
        copy_of: Option<&str>,
        target: &PackageTarget,
    ) -> Result<CertificateEntry, ExtensionError> {
        check_name(name)?;
        let _writing = write_lock();
        let (source, design, files): (Option<Manifest>, CertificateFile, Files) = match copy_of {
            None => (None, starter_design(), Vec::new()),
            Some(id) => {
                let (checked, index) = self.part_to_copy(id, Kind::Certificate)?;
                let design = checked.manifest.certificates[index].content.clone();
                let files = self.files_to_copy(&checked.manifest.id, &paths(&design.files()))?;
                (Some(checked.manifest), design, files)
            }
        };
        let id = self.add_part(
            db,
            target,
            NewPart {
                kind: Kind::Certificate,
                name,
                content: design,
                source: source.as_ref(),
                files,
                read: CertificateFile::from_value,
                list: |manifest| &mut manifest.certificates,
            },
        )?;
        Ok(self.part_entry(&id, Kind::Certificate))
    }

    /// Replaces the name and the whole design of the certificate design
    /// `id` ([`CertificateChange`]), of a package an editor made
    /// ([`ExtensionError::ReadOnly`] otherwise); its package's name,
    /// version, author, description and licence stay. The files
    /// the design named before and names no longer are removed. A design
    /// against the rules, or naming a file the package does not have, is
    /// [`ExtensionError::Invalid`] with its field
    /// (`certificate.fields[3].x`, `name`).
    pub fn update_certificate_design(
        &self,
        db: &Database,
        id: &str,
        change: &CertificateChange,
    ) -> Result<CertificateEntry, ExtensionError> {
        check_name(&change.name)?;
        let design = CertificateFile::from_value(&change.design)?;
        let _writing = write_lock();
        let (checked, index) = self.own_part(db, id, Kind::Certificate)?;
        let mut manifest = checked.manifest;
        let before = manifest.certificates[index].content.files();
        let removed = no_longer_named(&before, &design.files());
        manifest.certificates[index].name.clone_from(&change.name);
        manifest.certificates[index].content = design;
        self.change_package(&manifest, &[], removed)?;
        Ok(self.part_entry(id, Kind::Certificate))
    }

    /// Puts `bytes` into the package of the certificate design `id` as the
    /// file `path`, replacing one there: an image (PNG, JPEG, WebP, SVG; an
    /// SVG with only its harmless parts) or a font (WOFF2, WOFF, TTF, OTF),
    /// told by its first bytes, which must fit the path's extension
    /// (`images/frame.svg`, `fonts/club-serif.woff2`), by the rules and
    /// limits of a package's files. The design is not changed: it names the
    /// file once it is there. What is refused is [`ExtensionError::Invalid`]
    /// naming the file; a design of an uploaded package is
    /// [`ExtensionError::ReadOnly`].
    pub fn put_certificate_file(
        &self,
        db: &Database,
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
        let (checked, index) = self.own_part(db, id, Kind::Certificate)?;
        refuse_named_by_others(&checked.manifest, Kind::Certificate, index, path)?;
        self.change_package(&checked.manifest, &[(path.to_owned(), &bytes)], Vec::new())?;
        Ok(self.part_entry(id, Kind::Certificate))
    }

    /// Removes the file `path` (an image or a font) from the package of
    /// the certificate design `id`. One the design still names is refused
    /// as [`Reason::MissingFile`] with the field that names it; a file that
    /// is not there changes nothing.
    pub fn delete_certificate_file(
        &self,
        db: &Database,
        id: &str,
        path: &str,
    ) -> Result<CertificateEntry, ExtensionError> {
        font_or_image(path)?;
        let _writing = write_lock();
        let (checked, index) = self.own_part(db, id, Kind::Certificate)?;
        if !checked.files.contains_key(path) {
            return Ok(self.part_entry(id, Kind::Certificate));
        }
        if let Some(used) = checked.manifest.certificates[index]
            .content
            .files()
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
        refuse_named_by_others(&checked.manifest, Kind::Certificate, index, path)?;
        self.change_package(&checked.manifest, &[], vec![path.to_owned()])?;
        Ok(self.part_entry(id, Kind::Certificate))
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
