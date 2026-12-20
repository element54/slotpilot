//! Themes made and changed through the service: a new theme from a name,
//! maybe as a copy of another ([`Extensions::create_theme`]); its name,
//! colours, fonts and how its background fills the page
//! ([`Extensions::update_theme`]); a file at a time in one of its places
//! ([`ThemeSlot`], [`Extensions::put_theme_file`],
//! [`Extensions::delete_theme_file`]).
//!
//! Every change holds the write lock, checks the package as it will be by
//! every rule before anything is written, and writes so that the package
//! keeps every rule at every moment: a new file goes in under a name no
//! other file has, then the manifest is replaced, then files no longer
//! named are removed. Files are written to a hidden folder of
//! `extensions/` first and moved in from there, so the package's folder
//! never holds a half-written file nor one of the hidden temporary files
//! that a listing would refuse. The standard and the built-in themes are
//! refused ([`Extensions::check_changeable`]).
//!
//! An editor puts a part it makes where [`PackageTarget`] says: into a new
//! package, under an id from the package's name, which it marks its own in
//! the database ([`crate::extension_state::PackageState::own`]), or into a
//! package of its own already there. The part's id comes from the part's
//! name, told apart from the package's other parts (`club/club-colours`);
//! files it brings along that clash with the package's get other names,
//! and the part names them so. It changes only parts of its own packages:
//! a part of an uploaded package is [`ExtensionError::ReadOnly`], to be
//! copied. Renaming a part leaves its package's name. A part of a package
//! of its own is removed with the files only it names
//! ([`Extensions::remove_part`]); the last one only with the package.
//!
//! Certificate designs and layouts are made and changed the same way, with
//! the helpers here ([`super::edit_certificate`], [`super::edit_layout`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Cursor, Write};
use std::path::Path;

use serde::Serialize;
use serde_json::{Map, Value, json};

use super::check::check_content;
use super::install::INCOMING_PREFIX;
use super::listing::plain_files;
use super::lock::holding_write_lock;
use super::{
    BUILTIN_PREFIX, CheckedPackage, EXTENSION_API, ExtensionError, Extensions, FileKind,
    FolderSource, FontType, Invalid, Kind, MANIFEST_FILE, MAX_ID_CHARS, MAX_NAME_CHARS, Manifest,
    MemorySource, PackageSource, Part, PartEntry, ReadSeek, Reason, STANDARD_THEME, ThemeEntry,
    check_package, is_reserved_id, is_valid_id, kind_of, manifest_field, part_id, reader_field,
    split_part_id, write_lock,
};
use crate::atomic_file::{self, AtomicFile};
use crate::builtin_themes;
use crate::db::Database;
use crate::photos::ImageType;
use crate::theme::{self, FileUse, Fit, FontStyle, GENERIC_FAMILIES, ThemeFile};

/// Files of a package by path.
pub(super) type Files = Vec<(String, Vec<u8>)>;

/// The version a new package starts with.
pub(super) const FIRST_VERSION: &str = "1.0.0";

/// Where an editor puts a part it makes ([`Extensions::create_theme`],
/// [`Extensions::create_layout`], [`Extensions::create_certificate_design`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageTarget {
    /// A new package of its own, named as given (`None`: as the part),
    /// its id from that name.
    New(Option<String>),
    /// The package with this id, one an editor made: one not there (or a
    /// theme built in) is [`ExtensionError::UnknownPackage`], an uploaded
    /// one [`ExtensionError::ReadOnly`], one with a problem
    /// [`ExtensionError::Unusable`].
    Existing(String),
}

impl Default for PackageTarget {
    /// A new package named as the part.
    fn default() -> Self {
        PackageTarget::New(None)
    }
}

/// What removing a part did ([`Extensions::remove_part`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Removed {
    /// The part went; its package keeps the others.
    Part(Kind),
    /// It was the last part: the whole package went.
    Package(Kind),
}

impl Removed {
    /// The kind of the part removed.
    pub fn kind(self) -> Kind {
        match self {
            Removed::Part(kind) | Removed::Package(kind) => kind,
        }
    }
}

/// `path` told apart by the number `n`: `images/logo-2.svg`,
/// `LICENSE-2`.
fn numbered_path(path: &str, n: usize) -> String {
    let (folder, name) = match path.rsplit_once('/') {
        Some((folder, name)) => (Some(folder), name),
        None => (None, path),
    };
    let name = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => format!("{stem}-{n}.{extension}"),
        _ => format!("{name}-{n}"),
    };
    match folder {
        Some(folder) => format!("{folder}/{name}"),
        None => name,
    }
}

/// An id within the package of `manifest` for a part named `name` of the
/// kind `kind`: from the name as a package's ([`id_from_name_or`], the
/// kind's word if it gives none), `-2`, `-3`, … where another part has it.
fn free_part_id(manifest: &Manifest, name: &str, kind: Kind) -> String {
    let base = id_from_name_or(name, kind.as_str());
    let parts = manifest.parts();
    let taken = |id: &str| parts.iter().any(|part| part.id == id);
    numbered_id(&base, taken)
}

/// `base` if `taken` says it is not, else the first of `base-2`,
/// `base-3`, … that is not, within [`MAX_ID_CHARS`].
fn numbered_id(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_owned();
    }
    (2..)
        .map(|n| {
            let suffix = format!("-{n}");
            let mut start = base.to_owned();
            start.truncate(MAX_ID_CHARS - suffix.len());
            format!("{}{suffix}", start.trim_end_matches('-'))
        })
        .find(|id| !taken(id))
        .expect("some number is free")
}

/// `content` with every text that is a path of `renamed` written as its
/// new path, read again by `read`: the files a part names, moved.
fn with_paths<T: Serialize>(
    content: T,
    renamed: &BTreeMap<String, String>,
    read: impl Fn(&Value) -> Result<T, Invalid>,
) -> Result<T, Invalid> {
    fn walk(value: &mut Value, renamed: &BTreeMap<String, String>) {
        match value {
            Value::String(text) => {
                if let Some(path) = renamed.get(text.as_str()) {
                    text.clone_from(path);
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|item| walk(item, renamed)),
            Value::Object(map) => map.values_mut().for_each(|item| walk(item, renamed)),
            _ => {}
        }
    }
    if renamed.is_empty() {
        return Ok(content);
    }
    let mut value = serde_json::to_value(&content).expect("a part is JSON");
    walk(&mut value, renamed);
    read(&value)
}

/// A part an editor makes ([`Extensions::add_part`]): its kind, name and
/// content, the manifest of the package it is copied from, the files it
/// brings along, and how its kind is read and listed.
pub(super) struct NewPart<'a, T> {
    pub kind: Kind,
    pub name: &'a str,
    pub content: T,
    pub source: Option<&'a Manifest>,
    pub files: Files,
    pub read: fn(&Value) -> Result<T, Invalid>,
    pub list: fn(&mut Manifest) -> &mut Vec<Part<T>>,
}

/// A place for a file in a theme: the logo or the background image of a
/// colour scheme, or a file of a font (`font-text-0` is the first file of
/// the text font).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeSlot {
    Logo { dark: bool },
    Background { dark: bool },
    Font { slot: String, index: usize },
}

impl ThemeSlot {
    /// The slot named `name`: `logo-light`, `logo-dark`,
    /// `background-light`, `background-dark`, or `font-<slot>-<n>` for a
    /// font slot (`text`, `numbers`, `headings`) and a file from 0 below
    /// [`theme::MAX_FONT_FILES`].
    pub fn parse(name: &str) -> Option<ThemeSlot> {
        match name {
            "logo-light" => return Some(ThemeSlot::Logo { dark: false }),
            "logo-dark" => return Some(ThemeSlot::Logo { dark: true }),
            "background-light" => return Some(ThemeSlot::Background { dark: false }),
            "background-dark" => return Some(ThemeSlot::Background { dark: true }),
            _ => {}
        }
        let (slot, index) = name.strip_prefix("font-")?.rsplit_once('-')?;
        let digits = !index.is_empty()
            && index.bytes().all(|b| b.is_ascii_digit())
            && (index == "0" || !index.starts_with('0'));
        let index: usize = index.parse().ok().filter(|_| digits)?;
        (index < theme::MAX_FONT_FILES && theme::font_slots().any(|known| known == slot)).then(
            || ThemeSlot::Font {
                slot: slot.to_owned(),
                index,
            },
        )
    }

    /// Its name, as [`parse`](Self::parse) reads it.
    pub fn name(&self) -> String {
        match self {
            ThemeSlot::Logo { dark } => format!("logo-{}", scheme(*dark)),
            ThemeSlot::Background { dark } => format!("background-{}", scheme(*dark)),
            ThemeSlot::Font { slot, index } => format!("font-{slot}-{index}"),
        }
    }

    /// Where in the theme the file is named, e.g. `logo.light` or
    /// `fonts.text.files[0].file`.
    pub fn field(&self) -> String {
        match self {
            ThemeSlot::Logo { dark } => format!("logo.{}", scheme(*dark)),
            ThemeSlot::Background { dark } => format!("background.{}", scheme(*dark)),
            ThemeSlot::Font { slot, index } => format!("fonts.{slot}.files[{index}].file"),
        }
    }

    fn is_font(&self) -> bool {
        matches!(self, ThemeSlot::Font { .. })
    }

    /// The path a file of the type `extension` gets in the package, before
    /// one taken is told apart: `images/logo-light.svg`,
    /// `fonts/text-0.woff2`.
    fn path(&self, extension: &str) -> String {
        match self {
            ThemeSlot::Font { slot, index } => format!("fonts/{slot}-{index}.{extension}"),
            other => format!("images/{}.{extension}", other.name()),
        }
    }
}

fn scheme(dark: bool) -> &'static str {
    if dark { "dark" } else { "light" }
}

/// What a theme's values become ([`Extensions::update_theme`]): everything
/// but the files, which change through their slots.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThemeChange {
    pub name: String,
    /// Colours by public design value, in hex.
    pub light: BTreeMap<String, String>,
    pub dark: BTreeMap<String, String>,
    /// Fonts by slot; a slot left out is the base's again, its files gone.
    pub fonts: BTreeMap<String, FontChange>,
    /// How the background image fills the page; `None`: `cover`.
    pub fit: Option<Fit>,
}

/// A font of [`ThemeChange`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontChange {
    pub family: String,
    /// The weight and style of each of the font's files, in their order;
    /// `None` keeps them as they are. Shorter than the files the font has,
    /// the files past its end are removed (none: a bundled or generic
    /// family); longer, it is refused, as a file is uploaded through its
    /// slot first.
    pub files: Option<Vec<FontFileChange>>,
}

/// The weight and style of a font file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontFileChange {
    /// A weight from 1 to 1000 (`400`), or two (`100 900`).
    pub weight: Option<String>,
    pub style: Option<FontStyle>,
}

/// What comes with a font file put into its slot
/// ([`Extensions::put_theme_file`]): the family, needed when the slot has
/// no font yet and else changed if given, and the file's weight and style,
/// kept as they were for a file replaced unless given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontUpload {
    pub family: Option<String>,
    pub file: FontFileChange,
}

/// The id a theme named `name` gets, before one taken is told apart:
/// letters and digits in lower case (German and other accented Latin
/// letters written plainly), anything else a `-`, at most
/// [`MAX_ID_CHARS`]; never one starting with [`BUILTIN_PREFIX`] (it is
/// taken off), `theme` if nothing is left.
pub fn id_from_name(name: &str) -> String {
    id_from_name_or(name, Kind::Theme.as_str())
}

/// The id a package named `name` gets as [`id_from_name`] has it, but
/// `fallback` if nothing is left.
pub(super) fn id_from_name_or(name: &str, fallback: &str) -> String {
    let mut id = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        let plain = match c {
            'a'..='z' | '0'..='9' => {
                id.push(c);
                continue;
            }
            'ä' | 'æ' => "ae",
            'ö' | 'œ' => "oe",
            'ü' => "ue",
            'ß' => "ss",
            'à' | 'á' | 'â' | 'ã' | 'å' | 'ā' | 'ą' => "a",
            'ç' | 'ć' | 'č' => "c",
            'ď' | 'đ' => "d",
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => "e",
            'ì' | 'í' | 'î' | 'ï' => "i",
            'ł' => "l",
            'ñ' | 'ń' | 'ň' => "n",
            'ò' | 'ó' | 'ô' | 'õ' | 'ø' => "o",
            'ř' => "r",
            'ś' | 'š' => "s",
            'ť' => "t",
            'ù' | 'ú' | 'û' | 'ů' => "u",
            'ý' | 'ÿ' => "y",
            'ź' | 'ż' | 'ž' => "z",
            _ => "-",
        };
        if plain == "-" {
            if !id.is_empty() && !id.ends_with('-') {
                id.push('-');
            }
        } else {
            id.push_str(plain);
        }
    }
    let mut id = id.trim_matches('-').to_owned();
    while let Some(rest) = id.strip_prefix(BUILTIN_PREFIX) {
        id = rest.trim_start_matches('-').to_owned();
    }
    id.truncate(MAX_ID_CHARS);
    let id = id.trim_end_matches('-');
    if id.is_empty() {
        fallback.to_owned()
    } else {
        id.to_owned()
    }
}

pub(super) fn invalid(reason: Reason, field: &str, detail: impl Into<String>) -> Invalid {
    Invalid::new(reason, detail).with_field(field)
}

/// Checks a package's name as the manifest takes it, and that it has no
/// control characters.
pub(super) fn check_name(name: &str) -> Result<(), Invalid> {
    if name.trim().is_empty()
        || name.chars().count() > MAX_NAME_CHARS
        || name.chars().any(char::is_control)
    {
        return Err(invalid(
            Reason::BadValue,
            "name",
            format!("the name must be 1 to {MAX_NAME_CHARS} characters, not blank"),
        ));
    }
    Ok(())
}

/// The type of a font file from its first bytes.
pub(super) fn font_type(bytes: &[u8]) -> Option<FontType> {
    if bytes.starts_with(b"wOF2") {
        Some(FontType::Woff2)
    } else if bytes.starts_with(b"wOFF") {
        Some(FontType::Woff)
    } else if bytes.starts_with(b"OTTO") {
        Some(FontType::Otf)
    } else if bytes.starts_with(b"\0\x01\0\0") || bytes.starts_with(b"true") {
        Some(FontType::Ttf)
    } else {
        None
    }
}

pub(super) fn font_extension(font: FontType) -> &'static str {
    match font {
        FontType::Woff2 => "woff2",
        FontType::Woff => "woff",
        FontType::Ttf => "ttf",
        FontType::Otf => "otf",
    }
}

/// The files a theme names.
fn named(theme: &ThemeFile) -> BTreeSet<String> {
    paths(&theme.files())
}

/// The paths of the files named.
pub(super) fn paths(uses: &[FileUse]) -> BTreeSet<String> {
    uses.iter().map(|used| used.path.clone()).collect()
}

/// Whether the file `path` of a package is a text (a licence, a read-me),
/// which a copy of a part takes with it.
fn is_text(path: &str) -> bool {
    kind_of(path) == Some(FileKind::Text)
}

/// A refusal of a check of a package of the editors, its field named as
/// the part's reader names it ([`reader_field`]): an editor's package
/// holds one part.
pub(super) fn for_editor(invalid: Invalid) -> Invalid {
    match &invalid.field {
        Some(field) => {
            let field = reader_field(field);
            invalid.with_field(field)
        }
        None => invalid,
    }
}

/// Refuses the file `path` of the package of `manifest` if a part but the
/// one at `index` of the kind `kind` names it, as
/// [`Reason::DuplicatePath`] with the file and the field that names it: a
/// part's files are its own, so that putting or deleting one changes no
/// other part.
pub(super) fn refuse_named_by_others(
    manifest: &Manifest,
    kind: Kind,
    index: usize,
    path: &str,
) -> Result<(), Invalid> {
    let own = format!("{}[{index}]", kind.list());
    let lower = path.to_lowercase();
    let other = manifest.files().into_iter().find(|used| {
        used.path.to_lowercase() == lower
            && !used
                .field
                .strip_prefix(&own)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[']))
    });
    match other {
        Some(used) => Err(Invalid::new(
            Reason::DuplicatePath,
            format!(
                "{path:?} is a file of another part of the package ({})",
                used.field
            ),
        )
        .with_file(path)
        .with_field(used.field)),
        None => Ok(()),
    }
}

/// The files named `before` a change and no longer `after` it: those to
/// remove.
pub(super) fn no_longer_named(before: &[FileUse], after: &[FileUse]) -> Vec<String> {
    let after: BTreeSet<&str> = after.iter().map(|used| used.path.as_str()).collect();
    before
        .iter()
        .map(|used| used.path.as_str())
        .filter(|path| !after.contains(path))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// Checks `bytes` as the file `path` of the kind `kind` by the rules of a
/// package's files (its size, its first bytes, an image's size in pixels)
/// and gives what is to be written: an SVG image with only its harmless
/// parts. What is refused names `path` as its file.
pub(super) fn ready_file(kind: FileKind, bytes: &[u8], path: &str) -> Result<Vec<u8>, Invalid> {
    if bytes.len() as u64 > kind.max_bytes() {
        return Err(Invalid::new(
            Reason::FileTooLarge,
            format!("{path:?} is larger than {} bytes", kind.max_bytes()),
        )
        .with_file(path));
    }
    let bytes = if kind == FileKind::Image(ImageType::Svg) {
        crate::svg::sanitize(bytes).map_err(|error| {
            Invalid::new(Reason::TypeMismatch, format!("{path:?}: {error}")).with_file(path)
        })?
    } else {
        bytes.to_vec()
    };
    let source = MemorySource {
        files: BTreeMap::from([(path.to_owned(), bytes)]),
    };
    check_content(&source, path, kind)?;
    Ok(source.files.into_values().next().expect("the file put in"))
}

/// The theme's file at `slot`, if it has one.
fn file_at(theme: &ThemeFile, slot: &ThemeSlot) -> Option<String> {
    match slot {
        ThemeSlot::Logo { dark } => if *dark {
            &theme.logo.dark
        } else {
            &theme.logo.light
        }
        .clone(),
        ThemeSlot::Background { dark } => if *dark {
            &theme.background.images.dark
        } else {
            &theme.background.images.light
        }
        .clone(),
        ThemeSlot::Font { slot, index } => theme
            .fonts
            .get(slot)
            .and_then(|font| font.files.get(*index))
            .map(|file| file.file.clone()),
    }
}

/// A package's files as a check sees them after a change: those in its
/// folder, with some written anew or added and some removed.
struct Changed<'a> {
    folder: FolderSource,
    /// New content by path; `None`: removed.
    changes: BTreeMap<String, Option<&'a [u8]>>,
}

impl PackageSource for Changed<'_> {
    fn files(&self) -> Result<Vec<(String, u64)>, Invalid> {
        let mut files: Vec<(String, u64)> = self
            .folder
            .files()?
            .into_iter()
            .filter(|(path, _)| !self.changes.contains_key(path))
            .collect();
        files.extend(
            self.changes
                .iter()
                .filter_map(|(path, bytes)| Some((path.clone(), (*bytes)?.len() as u64))),
        );
        files.sort();
        Ok(files)
    }

    fn open(&self, path: &str) -> io::Result<Box<dyn ReadSeek + '_>> {
        match self.changes.get(path) {
            Some(Some(bytes)) => Ok(Box::new(Cursor::new(*bytes))),
            Some(None) => Err(io::ErrorKind::NotFound.into()),
            None => self.folder.open(path),
        }
    }
}

impl Extensions {
    /// Makes a theme named `name` in the data folder where `target` says
    /// ([`PackageTarget`]): empty, or a copy of the theme `copy_of` with
    /// its values and the files it names (of the standard, empty too). A
    /// new package's id comes from its name ([`id_from_name`]), told apart
    /// from those taken (`-2`, `-3`, …) and never reserved; the theme's id
    /// within the package from its own name, told apart from the package's
    /// other parts. A theme to copy that is not there is
    /// [`ExtensionError::Unknown`], one with a problem
    /// [`ExtensionError::Unusable`]; any theme may be copied, also one of
    /// an uploaded package.
    pub fn create_theme(
        &self,
        db: &Database,
        name: &str,
        copy_of: Option<&str>,
        target: &PackageTarget,
    ) -> Result<ThemeEntry, ExtensionError> {
        check_name(name)?;
        let _writing = write_lock();
        let (source, theme, files) = match copy_of {
            None | Some(STANDARD_THEME) => (None, ThemeFile::default(), Vec::new()),
            Some(id) => self.theme_to_copy(id)?,
        };
        let id = self.add_part(
            db,
            target,
            NewPart {
                kind: Kind::Theme,
                name,
                content: theme,
                source: source.as_ref(),
                files,
                read: ThemeFile::from_value,
                list: |manifest| &mut manifest.themes,
            },
        )?;
        Ok(self.theme_entry(&id))
    }

    /// Adds `part` where `target` says, under the write lock the caller
    /// holds, and gives its id (`<package>/<part>`): to a new package of
    /// its own ([`Extensions::new_package`], [`Extensions::add_package`]),
    /// or to a package of its own already there, whose name, version,
    /// author, description and licence stay. The part's id comes from its
    /// name (the kind's word if the name gives none), told apart from the
    /// package's other parts (`-2`, `-3`, …). A file it brings that the
    /// package has under its path (in any case) gets a free one
    /// (`images/logo-2.svg`), which the part names; a text that is there
    /// the same is not taken twice.
    pub(super) fn add_part<T: Serialize>(
        &self,
        db: &Database,
        target: &PackageTarget,
        part: NewPart<'_, T>,
    ) -> Result<String, ExtensionError> {
        debug_assert!(holding_write_lock());
        let NewPart {
            kind,
            name,
            content,
            source,
            files,
            read,
            list,
        } = part;
        match target {
            PackageTarget::New(package_name) => {
                let package_name = match package_name {
                    Some(package_name) => {
                        check_name(package_name).map_err(|invalid| {
                            let detail = format!("the package's {}", invalid.detail);
                            Invalid {
                                detail,
                                ..invalid.with_field("package.name")
                            }
                        })?;
                        package_name.as_str()
                    }
                    None => name,
                };
                let mut manifest = self.new_package(package_name, source, kind);
                let part = free_part_id(&manifest, name, kind);
                list(&mut manifest).push(Part::new(part.clone(), name, content));
                self.add_package(db, &manifest, &files)?;
                Ok(part_id(&manifest.id, &part))
            }
            PackageTarget::Existing(package) => {
                let checked = self.own_package(db, package)?;
                let root = self.folder.join(package);
                let mut taken: BTreeSet<String> = checked
                    .files
                    .keys()
                    .map(|path| path.to_lowercase())
                    .collect();
                let mut renamed = BTreeMap::new();
                let mut added = Vec::new();
                for (path, bytes) in files {
                    let lower = path.to_lowercase();
                    if taken.contains(&lower) {
                        if is_text(&path)
                            && checked.files.contains_key(&path)
                            && fs::read(root.join(&path)).is_ok_and(|have| have == bytes)
                        {
                            continue;
                        }
                        let free = (2..)
                            .map(|n| numbered_path(&path, n))
                            .find(|free| !taken.contains(&free.to_lowercase()))
                            .expect("some name is free");
                        taken.insert(free.to_lowercase());
                        renamed.insert(path, free.clone());
                        added.push((free, bytes));
                    } else {
                        taken.insert(lower);
                        added.push((path, bytes));
                    }
                }
                let content = with_paths(content, &renamed, read).map_err(for_editor)?;
                let mut manifest = checked.manifest;
                let part = free_part_id(&manifest, name, kind);
                list(&mut manifest).push(Part::new(part.clone(), name, content));
                let added: Vec<(String, &[u8])> = added
                    .iter()
                    .map(|(path, bytes)| (path.clone(), bytes.as_slice()))
                    .collect();
                self.change_package(&manifest, &added, Vec::new())?;
                Ok(part_id(package, &part))
            }
        }
    }

    /// The package `id`, checked, to add a part to: one of the editors'
    /// own without a problem. See [`PackageTarget::Existing`].
    fn own_package(&self, db: &Database, id: &str) -> Result<CheckedPackage, ExtensionError> {
        let unknown = || ExtensionError::UnknownPackage(id.to_owned());
        if id == STANDARD_THEME || builtin_themes::is_builtin(id) || is_reserved_id(id) {
            return Err(unknown());
        }
        let package = self.get(id).map_err(|error| match error {
            ExtensionError::Unknown(_) => unknown(),
            error => error,
        })?;
        if !db.package_state(id)?.own {
            return Err(ExtensionError::ReadOnly(id.to_owned()));
        }
        match (package.checked, package.problem) {
            (Some(checked), _) => Ok(checked),
            (None, problem) => Err(ExtensionError::Unusable(problem.unwrap_or_else(|| {
                Invalid::new(Reason::Unreadable, "the package cannot be read")
            }))),
        }
    }

    /// The manifest of a new package of the editors named `name` for a
    /// part of the kind `kind`, without the part: one that copies keeps
    /// the author, description and licence of `source`'s package. Its id
    /// comes from the name ([`Extensions::free_id`], the kind's word if
    /// the name gives none).
    pub(super) fn new_package(
        &self,
        name: &str,
        source: Option<&Manifest>,
        kind: Kind,
    ) -> Manifest {
        Manifest {
            api: EXTENSION_API,
            id: self.free_id(name, kind.as_str()),
            name: name.to_owned(),
            version: FIRST_VERSION.to_owned(),
            author: source.and_then(|m| m.author.clone()),
            description: source.and_then(|m| m.description.clone()),
            license: source.and_then(|m| m.license.clone()),
            themes: Vec::new(),
            layouts: Vec::new(),
            certificates: Vec::new(),
            plugins: Vec::new(),
        }
    }

    /// The manifest, theme and files of the theme `id` to copy: a built-in
    /// one or a theme of a package in the data folder.
    fn theme_to_copy(
        &self,
        id: &str,
    ) -> Result<(Option<Manifest>, ThemeFile, Files), ExtensionError> {
        if let Some(builtin) = builtin_themes::builtin_theme(id) {
            let checked = builtin.checked.clone().map_err(ExtensionError::Unusable)?;
            let theme = checked
                .manifest
                .themes
                .first()
                .map(|part| part.content.clone())
                .unwrap_or_default();
            let named = named(&theme);
            let files = builtin
                .source
                .files
                .iter()
                .filter(|(path, _)| named.contains(*path) || is_text(path))
                .map(|(path, bytes)| (path.clone(), bytes.clone()))
                .collect();
            return Ok((Some(checked.manifest), theme, files));
        }
        let (checked, index) = self.part_to_copy(id, Kind::Theme)?;
        let theme = checked.manifest.themes[index].content.clone();
        let files = self.files_to_copy(&checked.manifest.id, &named(&theme))?;
        Ok((Some(checked.manifest), theme, files))
    }

    /// Adds the package of `manifest` with `files` (but the manifest) to
    /// the data folder as one of the editors' own, under the write lock:
    /// it is built in a hidden folder of `extensions/`, checked by every
    /// rule and renamed into place, so it is never seen half written.
    pub(super) fn add_package(
        &self,
        db: &Database,
        manifest: &Manifest,
        files: &Files,
    ) -> Result<(), ExtensionError> {
        debug_assert!(holding_write_lock());
        let id = &manifest.id;
        fs::create_dir_all(&self.folder)?;
        let staging = tempfile::Builder::new()
            .prefix(INCOMING_PREFIX)
            .tempdir_in(&self.folder)?;
        for (path, bytes) in files {
            let target = staging.path().join(path);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&target, bytes)?;
        }
        fs::write(
            staging.path().join(MANIFEST_FILE),
            manifest.to_json().as_bytes(),
        )?;
        let checked =
            check_package(&FolderSource::new(staging.path()), None, false).map_err(for_editor)?;
        debug_assert_eq!(&checked.manifest.id, id);
        let target = self.folder.join(id);
        self.forget(id);
        let moved = atomic_file::rename(staging.path(), &target);
        self.forget(id);
        moved?;
        // Moved away: nothing left to remove.
        let _ = staging.keep();
        db.set_package_own(id, true)?;
        Ok(())
    }

    /// The files `named` of the package `package` in the data folder, and
    /// its texts (a licence), to copy with one of its parts.
    pub(super) fn files_to_copy(
        &self,
        package: &str,
        named: &BTreeSet<String>,
    ) -> Result<Files, ExtensionError> {
        let mut found = Vec::new();
        plain_files(&self.folder.join(package), "", &mut found)?;
        let mut files = Vec::new();
        for (path, file) in found {
            if path != MANIFEST_FILE && (named.contains(&path) || is_text(&path)) {
                files.push((path, fs::read(file)?));
            }
        }
        Ok(files)
    }

    /// The part `id` (`<package>/<part>`) of the kind `kind` of a package
    /// in the data folder, checked, with its index in its list:
    /// [`ExtensionError::Unknown`] if there is none, [`ExtensionError::Unusable`]
    /// if its package has a problem.
    pub(super) fn part_to_copy(
        &self,
        id: &str,
        kind: Kind,
    ) -> Result<(CheckedPackage, usize), ExtensionError> {
        let unknown = || ExtensionError::Unknown(id.to_owned());
        let (package, part) = split_part_id(id).ok_or_else(unknown)?;
        if builtin_themes::is_builtin(package) {
            return Err(unknown());
        }
        let package = self.get(package)?;
        if package.part(part).is_none_or(|header| header.kind != kind) {
            return Err(unknown());
        }
        let checked = match (package.checked, package.problem) {
            (Some(checked), _) => checked,
            (None, problem) => {
                return Err(ExtensionError::Unusable(problem.unwrap_or_else(|| {
                    Invalid::new(Reason::Unreadable, "the package cannot be read")
                })));
            }
        };
        let index = checked
            .manifest
            .parts()
            .iter()
            .filter(|header| header.kind == kind)
            .position(|header| header.id == part)
            .ok_or_else(unknown)?;
        Ok((checked, index))
    }

    /// The part `id` as [`part_to_copy`](Self::part_to_copy) gives it, to
    /// change: only of a package an editor made, else
    /// [`ExtensionError::ReadOnly`].
    pub(super) fn own_part(
        &self,
        db: &Database,
        id: &str,
        kind: Kind,
    ) -> Result<(CheckedPackage, usize), ExtensionError> {
        let (checked, index) = self.part_to_copy(id, kind)?;
        if !db.package_state(&checked.manifest.id)?.own {
            return Err(ExtensionError::ReadOnly(id.to_owned()));
        }
        Ok((checked, index))
    }

    /// The theme `id` as listed, after it was written.
    fn theme_entry(&self, id: &str) -> ThemeEntry {
        self.theme(id).ok().flatten().unwrap_or_else(|| {
            let (package, part) = split_part_id(id).unwrap_or((id, id));
            ThemeEntry {
                id: id.to_owned(),
                package: package.to_owned(),
                part: part.to_owned(),
                name: part.to_owned(),
                version: None,
                builtin: false,
                problem: Some(Invalid::new(Reason::Unreadable, "the theme cannot be read")),
                checked: None,
            }
        })
    }

    /// The part `id` of the kind `kind` as listed, after it was written.
    pub(super) fn part_entry(&self, id: &str, kind: Kind) -> PartEntry {
        self.part(id, kind).ok().flatten().unwrap_or_else(|| {
            let (package, part) = split_part_id(id).unwrap_or((id, id));
            PartEntry {
                id: id.to_owned(),
                package: package.to_owned(),
                part: part.to_owned(),
                kind,
                name: part.to_owned(),
                version: None,
                problem: Some(Invalid::new(
                    Reason::Unreadable,
                    format!("the {} cannot be read", kind.as_str()),
                )),
                checked: None,
            }
        })
    }

    /// An id for a package named `name` (`fallback` if the name gives
    /// none) that no package has and none may not have.
    pub(super) fn free_id(&self, name: &str, fallback: &str) -> String {
        let base = id_from_name_or(name, fallback);
        numbered_id(&base, |id: &str| {
            !is_valid_id(id)
                || is_reserved_id(id)
                || self.folder.join(id).symlink_metadata().is_ok()
        })
    }

    /// Changes the name and values of the theme `id`
    /// ([`ThemeChange`]); its images stay. Values against the rules are
    /// [`ExtensionError::Invalid`] with the field (`dark.accent`).
    pub fn update_theme(
        &self,
        db: &Database,
        id: &str,
        change: &ThemeChange,
    ) -> Result<ThemeEntry, ExtensionError> {
        Extensions::check_changeable(id)?;
        check_name(&change.name)?;
        let _writing = write_lock();
        let (checked, index) = self.own_part(db, id, Kind::Theme)?;
        let current = checked.manifest.themes[index].content.clone();
        let mut fonts = Map::new();
        for (slot, font) in &change.fonts {
            let field = format!("fonts.{slot}");
            let have = current
                .fonts
                .get(slot)
                .map(|font| font.files.as_slice())
                .unwrap_or_default();
            let files: Vec<Value> = match &font.files {
                None => have
                    .iter()
                    .map(|file| serde_json::to_value(file).expect("a font file is JSON"))
                    .collect(),
                Some(described) => {
                    if described.len() > have.len() {
                        let at = format!("{field}.files[{}]", have.len());
                        return Err(invalid(
                            Reason::MissingFile,
                            &at,
                            format!("{at}: no such file; upload it to its slot first"),
                        )
                        .into());
                    }
                    described
                        .iter()
                        .zip(have)
                        .map(|(described, file)| font_file_json(&file.file, described))
                        .collect()
                }
            };
            let mut value = json!({"family": font.family});
            if !files.is_empty() {
                value["files"] = Value::Array(files);
            }
            fonts.insert(slot.clone(), value);
        }
        let mut background =
            serde_json::to_value(&current.background.images).expect("images are JSON");
        if let Some(fit) = change.fit {
            background["fit"] = serde_json::to_value(fit).expect("a fit is JSON");
        }
        let theme = json!({
            "light": change.light,
            "dark": change.dark,
            "fonts": fonts,
            "logo": current.logo,
            "background": background,
        });
        let theme = ThemeFile::from_value(&theme)?;
        let mut manifest = checked.manifest.clone();
        let removed = named(&current)
            .difference(&named(&theme))
            .cloned()
            .collect();
        manifest.themes[index].name.clone_from(&change.name);
        manifest.themes[index].content = theme;
        self.change_package(&manifest, &[], removed)?;
        Ok(self.theme_entry(id))
    }

    /// Puts `bytes` into the place `slot` of the theme `id`, replacing the
    /// file there: an image (PNG, JPEG, WebP, SVG; an SVG with only its
    /// harmless parts) for a logo or background, a font (WOFF2, WOFF, TTF,
    /// OTF) for a font's file, told by its first bytes, by the same limits
    /// as a package's files. A font file is the slot's index of the font's
    /// files: one more than it has adds one. `font` comes with a font file.
    pub fn put_theme_file(
        &self,
        db: &Database,
        id: &str,
        slot: &ThemeSlot,
        bytes: &[u8],
        font: &FontUpload,
    ) -> Result<ThemeEntry, ExtensionError> {
        Extensions::check_changeable(id)?;
        let field = slot.field();
        let (kind, extension) = if slot.is_font() {
            let font = font_type(bytes).ok_or_else(|| {
                invalid(
                    Reason::TypeMismatch,
                    &field,
                    format!("{field}: not a font (WOFF2, WOFF, TTF or OTF)"),
                )
            })?;
            (FileKind::Font(font), font_extension(font))
        } else {
            let image = ImageType::detect(bytes).ok_or_else(|| {
                invalid(
                    Reason::TypeMismatch,
                    &field,
                    format!("{field}: not an image (PNG, JPEG, WebP or SVG)"),
                )
            })?;
            (FileKind::Image(image), image.extension())
        };
        let probe = slot.path(extension);
        let bytes = ready_file(kind, bytes, &probe).map_err(|error| {
            let detail = format!("{field}: {}", error.detail);
            let mut error = error.with_field(&field);
            error.detail = detail;
            error.file = None;
            error
        })?;

        let _writing = write_lock();
        let (checked, index) = self.own_part(db, id, Kind::Theme)?;
        let current = checked.manifest.themes[index].content.clone();
        let old = file_at(&current, slot);
        // A path no other file has; the file replaced may keep its own if
        // nothing else names it.
        let at = manifest_field(Kind::Theme, index, &field);
        let others = checked
            .manifest
            .files()
            .iter()
            .filter(|used| used.field != at)
            .any(|used| Some(&used.path) == old.as_ref());
        let free = |path: &str| {
            let lower = path.to_lowercase();
            let own = old.as_deref() == Some(path) && !others;
            own || !checked
                .files
                .keys()
                .any(|have| have.to_lowercase() == lower)
        };
        let path = std::iter::once(probe.clone())
            .chain((2..).map(|n| {
                let (stem, extension) = probe.rsplit_once('.').expect("with an extension");
                format!("{stem}-{n}.{extension}")
            }))
            .find(|path| free(path))
            .expect("some name is free");

        let mut theme = serde_json::to_value(&current).expect("a theme is JSON");
        let set = |map: &mut Value, key: &str, value: Value| {
            if !map.is_object() {
                *map = json!({});
            }
            map[key] = value;
        };
        match slot {
            ThemeSlot::Logo { dark } => set(&mut theme["logo"], scheme(*dark), json!(path)),
            ThemeSlot::Background { dark } => {
                set(&mut theme["background"], scheme(*dark), json!(path));
            }
            ThemeSlot::Font {
                slot: font_slot,
                index,
            } => {
                let at = format!("fonts.{font_slot}");
                let have = current.fonts.get(font_slot);
                let family = match (&font.family, have) {
                    (Some(family), _) => family.clone(),
                    (None, Some(have)) => have.family.clone(),
                    (None, None) => {
                        let family = format!("{at}.family");
                        return Err(invalid(
                            Reason::BadFamily,
                            &family,
                            format!("{family}: the font has no family yet; give one"),
                        )
                        .into());
                    }
                };
                let files = have.map(|font| font.files.as_slice()).unwrap_or_default();
                if *index > files.len() {
                    let first = format!("{at}.files[{}]", files.len());
                    return Err(invalid(
                        Reason::BadValue,
                        &format!("{at}.files[{index}]"),
                        format!("{at}.files[{index}]: upload {first} first"),
                    )
                    .into());
                }
                let mut list: Vec<Value> = files
                    .iter()
                    .map(|file| serde_json::to_value(file).expect("a font file is JSON"))
                    .collect();
                let kept = files.get(*index);
                let described = FontFileChange {
                    weight: font
                        .file
                        .weight
                        .clone()
                        .or_else(|| kept.and_then(|f| f.weight).map(weight_text)),
                    style: font.file.style.or_else(|| kept.and_then(|f| f.style)),
                };
                let entry = font_file_json(&path, &described);
                if *index == list.len() {
                    list.push(entry);
                } else {
                    list[*index] = entry;
                }
                set(
                    &mut theme["fonts"],
                    font_slot.as_str(),
                    json!({"family": family, "files": list}),
                );
            }
        }
        let theme = ThemeFile::from_value(&theme)?;
        let removed = named(&current)
            .difference(&named(&theme))
            .cloned()
            .collect();
        let mut manifest = checked.manifest.clone();
        manifest.themes[index].content = theme;
        self.change_package(&manifest, &[(path, &bytes)], removed)?;
        Ok(self.theme_entry(id))
    }

    /// Takes the file out of the place `slot` of the theme `id`; the base's
    /// image or font shows again. A font's later files move up by one; a
    /// font left without files and with a family that is neither bundled
    /// nor generic is the base's again. Nothing there changes nothing.
    pub fn delete_theme_file(
        &self,
        db: &Database,
        id: &str,
        slot: &ThemeSlot,
    ) -> Result<ThemeEntry, ExtensionError> {
        Extensions::check_changeable(id)?;
        let _writing = write_lock();
        let (checked, index) = self.own_part(db, id, Kind::Theme)?;
        let current = checked.manifest.themes[index].content.clone();
        if file_at(&current, slot).is_none() {
            return Ok(self.theme_entry(id));
        }
        let mut theme = current.clone();
        match slot {
            ThemeSlot::Logo { dark } => {
                *if *dark {
                    &mut theme.logo.dark
                } else {
                    &mut theme.logo.light
                } = None;
            }
            ThemeSlot::Background { dark } => {
                *if *dark {
                    &mut theme.background.images.dark
                } else {
                    &mut theme.background.images.light
                } = None;
            }
            ThemeSlot::Font { slot, index } => {
                if let Some(font) = theme.fonts.get_mut(slot) {
                    font.files.remove(*index);
                    let known = GENERIC_FAMILIES.contains(&font.family.as_str())
                        || theme::bundled_families().contains(&font.family);
                    if font.files.is_empty() && !known {
                        theme.fonts.remove(slot);
                    }
                }
            }
        }
        let removed = named(&current)
            .difference(&named(&theme))
            .cloned()
            .collect();
        let mut manifest = checked.manifest.clone();
        manifest.themes[index].content = theme;
        self.change_package(&manifest, &[], removed)?;
        Ok(self.theme_entry(id))
    }

    /// Removes the part `id` (`<package>/<part>`) from its package, one of
    /// the editors' own, with the files only it names; what `db` keeps of
    /// the part goes with it. The last part goes only with the whole
    /// package, if `with_package` says so ([`Extensions::delete`]), else
    /// it is [`ExtensionError::LastPart`]. No such part is
    /// [`ExtensionError::Unknown`], one of an uploaded package
    /// [`ExtensionError::ReadOnly`], one of a package with a problem
    /// [`ExtensionError::Unusable`]; the standard and the built-in themes
    /// are [`ExtensionError::Builtin`]. What named the part (the theme
    /// chosen, a preset's view) finds it no more, as a part that is not
    /// there.
    pub fn remove_part(
        &self,
        db: &Database,
        id: &str,
        with_package: bool,
    ) -> Result<Removed, ExtensionError> {
        let unknown = || ExtensionError::Unknown(id.to_owned());
        let (package, part) = split_part_id(id).ok_or_else(unknown)?;
        Extensions::check_changeable(package)?;
        let _writing = write_lock();
        let found = self.get(package)?;
        let kind = found.part(part).ok_or_else(unknown)?.kind;
        if !db.package_state(package)?.own {
            return Err(ExtensionError::ReadOnly(id.to_owned()));
        }
        let checked = match (found.checked, found.problem) {
            (Some(checked), _) => checked,
            (None, problem) => {
                return Err(ExtensionError::Unusable(problem.unwrap_or_else(|| {
                    Invalid::new(Reason::Unreadable, "the package cannot be read")
                })));
            }
        };
        if checked.manifest.parts().len() == 1 {
            if !with_package {
                return Err(ExtensionError::LastPart(id.to_owned()));
            }
            self.delete_held(package, db)?;
            return Ok(Removed::Package(kind));
        }
        let mut manifest = checked.manifest;
        let before = paths(&manifest.files());
        manifest.themes.retain(|each| each.id != part);
        manifest.layouts.retain(|each| each.id != part);
        manifest.certificates.retain(|each| each.id != part);
        manifest.plugins.retain(|each| each.id != part);
        let after = paths(&manifest.files());
        let removed = before.difference(&after).cloned().collect();
        self.change_package(&manifest, &[], removed)?;
        db.forget_part_state(id)?;
        Ok(Removed::Part(kind))
    }

    /// Writes a change to the package of `manifest`, under the write lock:
    /// checks the package as it will be with the manifest `manifest`, the
    /// files `added` (new or written anew) and without those `removed`,
    /// then moves the new files in, replaces the manifest and removes the
    /// files no longer named, so that the package keeps every rule
    /// throughout; a file of `removed` that a part still names stays. A
    /// refusal names its field as the part's reader does ([`for_editor`]).
    pub(super) fn change_package(
        &self,
        manifest: &Manifest,
        added: &[(String, &[u8])],
        removed: Vec<String>,
    ) -> Result<(), ExtensionError> {
        // A file another part still names stays.
        let named = paths(&manifest.files());
        let removed: Vec<String> = removed
            .into_iter()
            .filter(|path| !named.contains(path))
            .collect();
        let id = manifest.id.as_str();
        let root = self.folder.join(id);
        let json = manifest.to_json();
        let mut changes: BTreeMap<String, Option<&[u8]>> = BTreeMap::new();
        for path in &removed {
            changes.insert(path.clone(), None);
        }
        for (path, bytes) in added {
            changes.insert(path.clone(), Some(bytes));
        }
        changes.insert(MANIFEST_FILE.to_owned(), Some(json.as_bytes()));
        check_package(
            &Changed {
                folder: FolderSource::new(&root),
                changes,
            },
            Some(id),
            false,
        )
        .map_err(for_editor)?;

        let staging = tempfile::Builder::new()
            .prefix(INCOMING_PREFIX)
            .tempdir_in(&self.folder)?;
        let written = (|| -> io::Result<()> {
            for (path, bytes) in added {
                let target = root.join(path);
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                put(staging.path(), &target, bytes)?;
            }
            put(staging.path(), &root.join(MANIFEST_FILE), json.as_bytes())?;
            for path in &removed {
                remove_file(&root, path);
            }
            Ok(())
        })();
        self.forget(id);
        Ok(written?)
    }
}

/// A font file in a manifest: its path, with the weight and style given.
fn font_file_json(path: &str, described: &FontFileChange) -> Value {
    let mut file = json!({"file": path});
    if let Some(weight) = &described.weight {
        // A number as a number, so it reads as the manifest has it.
        file["weight"] = match weight.parse::<u64>() {
            Ok(number) if !weight.starts_with('0') => json!(number),
            _ => json!(weight),
        };
    }
    if let Some(style) = described.style {
        file["style"] = serde_json::to_value(style).expect("a style is JSON");
    }
    file
}

fn weight_text(weight: theme::Weight) -> String {
    match weight {
        theme::Weight::One(weight) => weight.to_string(),
        theme::Weight::Range(from, to) => format!("{from} {to}"),
    }
}

/// Writes `bytes` to `target` all at once, by way of a file in `staging`,
/// a hidden folder of `extensions/`.
fn put(staging: &Path, target: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = AtomicFile::create_in(staging, ".file-")?;
    file.write_all(bytes)?;
    file.commit(target)
}

/// Removes the file `path` of the package at `root`, and folders that it
/// leaves empty; says so in the log if it cannot.
fn remove_file(root: &Path, path: &str) {
    let file = root.join(path);
    if let Err(error) = fs::remove_file(&file)
        && error.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!("cannot remove {}: {error}", file.display());
        return;
    }
    let mut folder = file.parent();
    while let Some(dir) = folder
        && dir != root
        && fs::remove_dir(dir).is_ok()
    {
        folder = dir.parent();
    }
}

#[cfg(test)]
mod tests;
