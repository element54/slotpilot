//! Layouts made and changed through the service: a new layout from a name
//! and the starter layout, a copy of another layout of the data folder or
//! a layout given whole ([`Extensions::create_layout`]); the whole layout
//! at once ([`Extensions::update_layout`]); an image at a time, by its
//! path in the package ([`Extensions::put_layout_file`],
//! [`Extensions::delete_layout_file`]).
//!
//! It works as the certificate design editor ([`super::edit_certificate`])
//! and with the theme editor's helpers ([`super::edit`]): every change
//! holds the write lock, checks the package as it will be by every rule
//! before anything is written, writes new files by way of a hidden folder
//! of `extensions/` and removes the files no longer named last, so the
//! package keeps every rule at every moment.
//!
//! An image is put first and named by the layout after (`update_layout`),
//! since a layout may name only files the package has. An image put is
//! kept until it is deleted or, once named, no longer named by a change of
//! the layout.
//!
//! A layout goes into a new package of its own or one already there
//! ([`PackageTarget`]), and only layouts of such packages, made here, are
//! changed: one of an uploaded package can be copied.
//!
//! None of this touches whether a layout is on
//! ([`crate::extension_state`]): a new one is on, a changed one stays as it
//! was.

use serde_json::Value;

use super::edit::{
    Files, NewPart, PackageTarget, check_name, no_longer_named, paths, ready_file,
    refuse_named_by_others,
};
use super::{
    ExtensionError, Extensions, FileKind, Invalid, Kind, LayoutEntry, Manifest, Reason, check_path,
    kind_of, write_lock,
};
use crate::db::Database;
use crate::layout_file::{LayoutFile, starter_layout};
use crate::photos::ImageType;

/// What a new layout starts from ([`Extensions::create_layout`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LayoutStart<'a> {
    /// The starter layout ([`starter_layout`]).
    Starter,
    /// A copy of the layout with this id (`<package>/<part>`) of the data
    /// folder: its layout, its package's author, description and licence,
    /// and the images it names.
    CopyOf(&'a str),
    /// The layout given, as a manifest's `layout` holds it, such as one of
    /// the race views built into the UI as a template. It can name no
    /// image, as the new package has none.
    Given(&'a Value),
}

/// What a layout becomes ([`Extensions::update_layout`]): its name and the
/// whole layout.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutChange {
    pub name: String,
    /// The layout as a manifest's `layout` holds it (its variants), read
    /// by [`LayoutFile::from_value`]; what it refuses has its field as in
    /// the manifest (`layout.variants.wide.blocks[3].x`).
    pub layout: Value,
}

impl Extensions {
    /// Makes a layout named `name` in the data folder from `start`, where
    /// `target` says ([`PackageTarget`]). A new package's id comes from its
    /// name as a theme's does ([`super::id_from_name`], `layout` if the
    /// name gives none), told apart from those taken (`-2`, `-3`, …) and
    /// never reserved; the layout's id within the package from its own
    /// name, told apart from the package's other parts. A layout to copy
    /// that is not in the data folder (also a theme's id) is
    /// [`ExtensionError::Unknown`], one with a problem
    /// [`ExtensionError::Unusable`]; any layout may be copied, also one of
    /// an uploaded package. A layout given against the rules is
    /// [`ExtensionError::Invalid`] with its field.
    pub fn create_layout(
        &self,
        db: &Database,
        name: &str,
        start: LayoutStart<'_>,
        target: &PackageTarget,
    ) -> Result<LayoutEntry, ExtensionError> {
        check_name(name)?;
        let given = match start {
            LayoutStart::Given(value) => Some(LayoutFile::from_value(value)?),
            _ => None,
        };
        let _writing = write_lock();
        let (source, layout, files): (Option<Manifest>, LayoutFile, Files) = match start {
            LayoutStart::CopyOf(id) => {
                let (checked, index) = self.part_to_copy(id, Kind::Layout)?;
                let layout = checked.manifest.layouts[index].content.clone();
                let files = self.files_to_copy(&checked.manifest.id, &paths(&layout.files()))?;
                (Some(checked.manifest), layout, files)
            }
            LayoutStart::Starter | LayoutStart::Given(_) => {
                (None, given.unwrap_or_else(starter_layout), Vec::new())
            }
        };
        let id = self.add_part(
            db,
            target,
            NewPart {
                kind: Kind::Layout,
                name,
                content: layout,
                source: source.as_ref(),
                files,
                read: LayoutFile::from_value,
                list: |manifest| &mut manifest.layouts,
            },
        )?;
        Ok(self.part_entry(&id, Kind::Layout))
    }

    /// Replaces the name and the whole layout of the layout `id`
    /// ([`LayoutChange`]), of a package an editor made
    /// ([`ExtensionError::ReadOnly`] otherwise); its package's name,
    /// version, author, description and licence stay. The images
    /// the layout named before and names no longer are removed. A layout
    /// against the rules, or naming an image the package does not have, is
    /// [`ExtensionError::Invalid`] with its field
    /// (`layout.variants.wide.blocks[3].x`, `name`).
    pub fn update_layout(
        &self,
        db: &Database,
        id: &str,
        change: &LayoutChange,
    ) -> Result<LayoutEntry, ExtensionError> {
        check_name(&change.name)?;
        let layout = LayoutFile::from_value(&change.layout)?;
        let _writing = write_lock();
        let (checked, index) = self.own_part(db, id, Kind::Layout)?;
        let mut manifest = checked.manifest;
        let before = manifest.layouts[index].content.files();
        let removed = no_longer_named(&before, &layout.files());
        manifest.layouts[index].name.clone_from(&change.name);
        manifest.layouts[index].content = layout;
        self.change_package(&manifest, &[], removed)?;
        Ok(self.part_entry(id, Kind::Layout))
    }

    /// Puts `bytes` into the package of the layout `id` as the image
    /// `path`, replacing one there: PNG, JPEG, WebP or SVG (an SVG with
    /// only its harmless parts), told by its first bytes, which must fit
    /// the path's extension (`images/sponsor.png`), by the rules and limits
    /// of a package's files. The layout is not changed: it names the image
    /// once it is there. What is refused is [`ExtensionError::Invalid`]
    /// naming the file; a layout of an uploaded package is
    /// [`ExtensionError::ReadOnly`].
    pub fn put_layout_file(
        &self,
        db: &Database,
        id: &str,
        path: &str,
        bytes: &[u8],
    ) -> Result<LayoutEntry, ExtensionError> {
        let wanted = image_path(path)?;
        let found = ImageType::detect(bytes)
            .map(FileKind::Image)
            .ok_or_else(|| {
                file_invalid(
                    Reason::TypeMismatch,
                    path,
                    "is no image (PNG, JPEG, WebP or SVG)",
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
        let (checked, index) = self.own_part(db, id, Kind::Layout)?;
        refuse_named_by_others(&checked.manifest, Kind::Layout, index, path)?;
        self.change_package(&checked.manifest, &[(path.to_owned(), &bytes)], Vec::new())?;
        Ok(self.part_entry(id, Kind::Layout))
    }

    /// Removes the image `path` from the package of the layout `id`. One
    /// the layout still names is refused as [`Reason::MissingFile`] with
    /// the field that names it; an image that is not there changes
    /// nothing.
    pub fn delete_layout_file(
        &self,
        db: &Database,
        id: &str,
        path: &str,
    ) -> Result<LayoutEntry, ExtensionError> {
        image_path(path)?;
        let _writing = write_lock();
        let (checked, index) = self.own_part(db, id, Kind::Layout)?;
        if !checked.files.contains_key(path) {
            return Ok(self.part_entry(id, Kind::Layout));
        }
        if let Some(used) = checked.manifest.layouts[index]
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
        refuse_named_by_others(&checked.manifest, Kind::Layout, index, path)?;
        self.change_package(&checked.manifest, &[], vec![path.to_owned()])?;
        Ok(self.part_entry(id, Kind::Layout))
    }
}

fn file_invalid(reason: Reason, path: &str, why: &str) -> Invalid {
    Invalid::new(reason, format!("{path:?}: {why}")).with_file(path)
}

/// The kind of the file `path` that may be put or deleted: a path by the
/// rules of a package, of an image (not the manifest, a text or a font).
fn image_path(path: &str) -> Result<FileKind, Invalid> {
    check_path(path)?;
    match kind_of(path) {
        Some(kind @ FileKind::Image(_)) => Ok(kind),
        _ => Err(file_invalid(
            Reason::ForbiddenFile,
            path,
            "is no image (.png .jpg .jpeg .webp .svg)",
        )),
    }
}

#[cfg(test)]
mod tests;
