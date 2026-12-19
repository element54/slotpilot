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
//! None of this touches whether a layout is on
//! ([`crate::extension_state`]): a new one is on, a changed one stays as it
//! was.

use serde_json::Value;

use super::edit::{FIRST_VERSION, Files, check_name, no_longer_named, ready_file};
use super::{
    CheckedPackage, EXTENSION_API, ExtensionError, Extensions, FileKind, Invalid, Kind,
    LayoutEntry, Manifest, Reason, check_path, kind_of, write_lock,
};
use crate::layout_file::{LayoutFile, starter_layout};
use crate::photos::ImageType;

/// The id of a layout whose name gives none.
const FALLBACK_ID: &str = "layout";

/// What a new layout starts from ([`Extensions::create_layout`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LayoutStart<'a> {
    /// The starter layout ([`starter_layout`]).
    Starter,
    /// A copy of the layout of the data folder with this id: its layout,
    /// author, description, licence and files.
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
    /// Makes a layout named `name` in the data folder from `start`. Its id
    /// comes from the name as a theme's does ([`super::id_from_name`],
    /// `layout` if the name gives none), told apart from those taken (`-2`,
    /// `-3`, …) and never reserved, so never a built-in race view's id or
    /// alias. A layout to copy that is not in the data folder (also a
    /// theme's id) is [`ExtensionError::Unknown`], one with a problem
    /// [`ExtensionError::Unusable`]; a layout given against the rules is
    /// [`ExtensionError::Invalid`] with its field.
    pub fn create_layout(
        &self,
        name: &str,
        start: LayoutStart<'_>,
    ) -> Result<LayoutEntry, ExtensionError> {
        check_name(name)?;
        let given = match start {
            LayoutStart::Given(value) => Some(LayoutFile::from_value(value)?),
            _ => None,
        };
        let _writing = write_lock();
        let (source, files): (Option<Manifest>, Files) = match start {
            LayoutStart::CopyOf(id) => {
                let checked = self.own_layout(id)?;
                (Some(checked.manifest), self.own_files(id)?)
            }
            LayoutStart::Starter | LayoutStart::Given(_) => (None, Vec::new()),
        };
        let id = self.free_id(name, Kind::Layout, FALLBACK_ID);
        let manifest = Manifest {
            api: EXTENSION_API,
            kind: Kind::Layout,
            id: id.clone(),
            name: name.to_owned(),
            version: FIRST_VERSION.to_owned(),
            author: source.as_ref().and_then(|m| m.author.clone()),
            description: source.as_ref().and_then(|m| m.description.clone()),
            license: source.as_ref().and_then(|m| m.license.clone()),
            theme: None,
            layout: Some(
                given
                    .or_else(|| source.and_then(|m| m.layout))
                    .unwrap_or_else(starter_layout),
            ),
            certificate: None,
            plugin: None,
        };
        self.add_package(&manifest, &files)?;
        Ok(self.layout_entry(&id))
    }

    /// Replaces the name and the whole layout of the layout `id`
    /// ([`LayoutChange`]); its version, author, description and licence
    /// stay. The images the layout named before and names no longer are
    /// removed. A layout against the rules, or naming an image the package
    /// does not have, is [`ExtensionError::Invalid`] with its field
    /// (`layout.variants.wide.blocks[3].x`, `name`).
    pub fn update_layout(
        &self,
        id: &str,
        change: &LayoutChange,
    ) -> Result<LayoutEntry, ExtensionError> {
        check_name(&change.name)?;
        let layout = LayoutFile::from_value(&change.layout)?;
        let _writing = write_lock();
        let checked = self.own_layout(id)?;
        let before = checked
            .manifest
            .layout
            .as_ref()
            .map(LayoutFile::files)
            .unwrap_or_default();
        let removed = no_longer_named(&before, &layout.files());
        let mut manifest = checked.manifest;
        manifest.name.clone_from(&change.name);
        manifest.layout = Some(layout);
        self.change_package(id, &manifest, &[], removed)?;
        Ok(self.layout_entry(id))
    }

    /// Puts `bytes` into the layout `id` as the image `path`, replacing one
    /// there: PNG, JPEG, WebP or SVG (an SVG with only its harmless parts),
    /// told by its first bytes, which must fit the path's extension
    /// (`images/sponsor.png`), by the rules and limits of a package's
    /// files. The layout is not changed: it names the image once it is
    /// there. What is refused is [`ExtensionError::Invalid`] naming the
    /// file.
    pub fn put_layout_file(
        &self,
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
        let checked = self.own_layout(id)?;
        self.change_package(
            id,
            &checked.manifest,
            &[(path.to_owned(), &bytes)],
            Vec::new(),
        )?;
        Ok(self.layout_entry(id))
    }

    /// Removes the image `path` from the layout `id`. One the layout still
    /// names is refused as [`Reason::MissingFile`] with the field that
    /// names it; an image that is not there changes nothing.
    pub fn delete_layout_file(&self, id: &str, path: &str) -> Result<LayoutEntry, ExtensionError> {
        image_path(path)?;
        let _writing = write_lock();
        let checked = self.own_layout(id)?;
        if !checked.files.contains_key(path) {
            return Ok(self.layout_entry(id));
        }
        if let Some(used) = checked
            .manifest
            .layout
            .as_ref()
            .map(LayoutFile::files)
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
        Ok(self.layout_entry(id))
    }

    /// The layout `id` in the data folder, checked.
    fn own_layout(&self, id: &str) -> Result<CheckedPackage, ExtensionError> {
        self.own_package(id, Kind::Layout)
    }

    /// The layout `id` as listed, after it was written.
    fn layout_entry(&self, id: &str) -> LayoutEntry {
        LayoutEntry::of_package(self.look(id)).unwrap_or_else(|| LayoutEntry {
            id: id.to_owned(),
            name: id.to_owned(),
            version: None,
            problem: Some(Invalid::new(
                Reason::Unreadable,
                "the layout cannot be read",
            )),
            checked: None,
        })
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
