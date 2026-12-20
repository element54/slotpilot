//! The files a package may hold: their kinds by name and the rules for
//! their paths.

use std::collections::BTreeMap;

use super::error::{Invalid, Reason};
use super::{
    MANIFEST_FILE, MAX_CODE_BYTES, MAX_DATA_BYTES, MAX_FONT_BYTES, MAX_IMAGE_BYTES,
    MAX_MANIFEST_BYTES, MAX_PATH_CHARS, MAX_PATH_DEPTH, MAX_SOUND_BYTES, MAX_TEXT_BYTES,
};
use crate::melodies::AudioType;
use crate::photos::ImageType;
use crate::profile_dir::is_windows_device;

/// The type of a font file, by its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontType {
    Woff2,
    Woff,
    Ttf,
    Otf,
}

impl FontType {
    /// The MIME type, for the `Content-Type` header.
    pub fn content_type(self) -> &'static str {
        match self {
            FontType::Woff2 => "font/woff2",
            FontType::Woff => "font/woff",
            FontType::Ttf => "font/ttf",
            FontType::Otf => "font/otf",
        }
    }

    /// Whether the file's first bytes are those of the type. TrueType and
    /// OpenType files share theirs.
    pub(super) fn fits(self, head: &[u8]) -> bool {
        match self {
            FontType::Woff2 => head.starts_with(b"wOF2"),
            FontType::Woff => head.starts_with(b"wOFF"),
            FontType::Ttf | FontType::Otf => [&b"\0\x01\0\0"[..], b"OTTO", b"true"]
                .iter()
                .any(|magic| head.starts_with(magic)),
        }
    }
}

/// What a file in a package is, by its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// `extension.json` at the top.
    Manifest,
    Font(FontType),
    Image(ImageType),
    /// A licence or read-me, never served.
    Text,
    /// A plugin's JavaScript (`.js`, `.mjs`), UTF-8.
    Script,
    /// A plugin's stylesheet (`.css`), UTF-8.
    Style,
    /// A plugin's sound, of the types of winner melodies.
    Sound(AudioType),
    /// A plugin's data (`.json`), JSON in UTF-8.
    Data,
}

impl FileKind {
    /// The most bytes of a file of the kind.
    pub fn max_bytes(self) -> u64 {
        match self {
            FileKind::Manifest => MAX_MANIFEST_BYTES,
            FileKind::Font(_) => MAX_FONT_BYTES,
            FileKind::Image(_) => MAX_IMAGE_BYTES,
            FileKind::Text => MAX_TEXT_BYTES,
            FileKind::Script | FileKind::Style => MAX_CODE_BYTES,
            FileKind::Sound(_) => MAX_SOUND_BYTES,
            FileKind::Data => MAX_DATA_BYTES,
        }
    }

    /// The MIME type of what may be served: all but the manifest and
    /// texts.
    pub fn content_type(self) -> Option<&'static str> {
        match self {
            FileKind::Font(font) => Some(font.content_type()),
            FileKind::Image(image) => Some(image.content_type()),
            FileKind::Script => Some("text/javascript; charset=utf-8"),
            FileKind::Style => Some("text/css; charset=utf-8"),
            FileKind::Sound(sound) => Some(sound.content_type()),
            FileKind::Data => Some("application/json"),
            FileKind::Manifest | FileKind::Text => None,
        }
    }
}

/// What a file at `path` in a package is, or `None` if a package may not
/// hold it. Extensions are in lower case.
pub fn kind_of(path: &str) -> Option<FileKind> {
    if path == MANIFEST_FILE {
        return Some(FileKind::Manifest);
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    if name.starts_with("LICENSE") {
        return Some(FileKind::Text);
    }
    let (_, extension) = name.rsplit_once('.')?;
    Some(match extension {
        "woff2" => FileKind::Font(FontType::Woff2),
        "woff" => FileKind::Font(FontType::Woff),
        "ttf" => FileKind::Font(FontType::Ttf),
        "otf" => FileKind::Font(FontType::Otf),
        "png" => FileKind::Image(ImageType::Png),
        "jpg" | "jpeg" => FileKind::Image(ImageType::Jpeg),
        "webp" => FileKind::Image(ImageType::Webp),
        "svg" => FileKind::Image(ImageType::Svg),
        "txt" | "md" => FileKind::Text,
        _ => return None,
    })
}

/// What a file at `path` in a package is, or `None` if it may not hold
/// it: [`kind_of`], and if the package holds a plugin (`code`) also
/// scripts (`.js`, `.mjs`), stylesheets (`.css`), sounds (`.ogg`, `.mp3`,
/// `.wav`) and data (`.json`).
pub fn file_kind_in(code: bool, path: &str) -> Option<FileKind> {
    if let Some(file) = kind_of(path) {
        return Some(file);
    }
    if !code {
        return None;
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    let (_, extension) = name.rsplit_once('.')?;
    Some(match extension {
        "js" | "mjs" => FileKind::Script,
        "css" => FileKind::Style,
        "ogg" => FileKind::Sound(AudioType::Ogg),
        "mp3" => FileKind::Sound(AudioType::Mp3),
        "wav" => FileKind::Sound(AudioType::Wav),
        "json" => FileKind::Data,
        _ => return None,
    })
}

pub(super) fn path_error(reason: Reason, path: &str, why: &str) -> Invalid {
    Invalid::new(reason, format!("{path:?}: {why}")).with_file(path)
}

/// The file `path` that a package may not hold; `code`: whether it holds
/// a plugin.
pub(super) fn forbidden_file(path: &str, code: bool) -> Invalid {
    path_error(
        Reason::ForbiddenFile,
        path,
        if code {
            "may not be in a package"
        } else {
            "may not be in a package without a plugin"
        },
    )
}

/// Checks the characters of a path in a package, that it stays inside it
/// and that Windows takes none of its parts for a device; with `limits`,
/// also its depth and length.
pub(super) fn check_path_parts(path: &str, limits: bool) -> Result<(), Invalid> {
    if path.starts_with('/') || path.contains('\\') || path.contains(':') {
        return Err(path_error(
            Reason::UnsafePath,
            path,
            "absolute, or with \\ or :",
        ));
    }
    let parts: Vec<&str> = path.split('/').collect();
    if parts.iter().any(|part| *part == ".." || *part == ".") {
        return Err(path_error(Reason::UnsafePath, path, "leaves its folder"));
    }
    for part in &parts {
        if part.is_empty() {
            return Err(path_error(Reason::BadPath, path, "has an empty part"));
        }
        if part.starts_with('.') {
            return Err(path_error(
                Reason::BadPath,
                path,
                "has a part starting with a dot",
            ));
        }
        if !part
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        {
            return Err(path_error(
                Reason::BadPath,
                path,
                "has characters other than A-Z, a-z, 0-9, ., _ and -",
            ));
        }
        if is_windows_device(part) {
            return Err(path_error(
                Reason::BadPath,
                path,
                "has a part Windows takes for a device (CON, NUL, COM1, …)",
            ));
        }
    }
    if limits && parts.len() > MAX_PATH_DEPTH {
        return Err(path_error(
            Reason::BadPath,
            path,
            &format!("is more than {MAX_PATH_DEPTH} levels deep"),
        ));
    }
    if limits && path.len() > MAX_PATH_CHARS {
        return Err(path_error(
            Reason::BadPath,
            path,
            &format!("is longer than {MAX_PATH_CHARS} characters"),
        ));
    }
    Ok(())
}

/// Checks a path in a package (`fonts/club.woff2`): parts of `A-Z a-z
/// 0-9 . _ -` separated by `/`, none starting with a dot, at most
/// [`MAX_PATH_DEPTH`] of them and [`MAX_PATH_CHARS`] characters in all.
pub fn check_path(path: &str) -> Result<(), Invalid> {
    check_path_parts(path, true)
}

/// Whether `name` is a leftover of macOS's archive tool or its file
/// manager, passed over in archives and folders alike.
pub(super) fn is_mac_leftover(path: &str) -> bool {
    path == "__MACOSX"
        || path.starts_with("__MACOSX/")
        || path == ".DS_Store"
        || path.ends_with("/.DS_Store")
}

/// Refuses two paths that are the same but for case, also a file named
/// like a folder.
pub(super) fn check_unique<'a>(paths: impl IntoIterator<Item = &'a str>) -> Result<(), Invalid> {
    let mut seen: BTreeMap<String, (&str, bool)> = BTreeMap::new();
    let mut add = |path: &'a str, folder: bool| -> Result<(), Invalid> {
        match seen.insert(path.to_lowercase(), (path, folder)) {
            Some((other, other_folder)) if !(folder && other_folder && other == path) => {
                Err(path_error(
                    Reason::DuplicatePath,
                    path,
                    &format!("clashes with {other:?}"),
                ))
            }
            _ => Ok(()),
        }
    };
    for path in paths {
        let mut end = 0;
        while let Some(slash) = path[end..].find('/') {
            end += slash;
            add(&path[..end], true)?;
            end += 1;
        }
        add(path, false)?;
    }
    Ok(())
}
