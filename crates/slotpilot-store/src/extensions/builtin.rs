//! Exporting the themes built into the program and the standard theme.

use std::io::{self, Read};

use super::install::zip_files;
use super::manifest::{Kind, Manifest, Part, is_valid_id};
use super::{BUILTIN_PREFIX, EXTENSION_API, MANIFEST_FILE, is_reserved_id};
use crate::builtin_themes::BuiltinTheme;
use crate::theme;

/// The id a built-in theme is exported under: without [`BUILTIN_PREFIX`],
/// so that the package imports as a theme of the user's own.
pub(super) fn export_id(id: &str) -> String {
    let free = id.strip_prefix(BUILTIN_PREFIX).unwrap_or(id);
    if is_valid_id(free) && !is_reserved_id(free) {
        free.to_owned()
    } else {
        TEMPLATE_ID.to_owned()
    }
}

/// The id and name of the standard theme's export, a template for a
/// theme of one's own: free to import.
pub(super) const TEMPLATE_ID: &str = "my-theme";
const TEMPLATE_NAME: &str = "My theme";

/// A built-in theme as a ZIP archive under its id for export
/// ([`export_id`]), with its manifest written for that id.
pub(super) fn export_builtin(theme: &BuiltinTheme) -> io::Result<Vec<u8>> {
    let id = export_id(&theme.id);
    let manifest = theme.checked.as_ref().ok().map(|checked| {
        let mut manifest = checked.manifest.clone();
        manifest.id.clone_from(&id);
        manifest.to_json().into_bytes()
    });
    let files = theme.source.files.iter().map(|(name, bytes)| {
        let content: &[u8] = match &manifest {
            Some(manifest) if name == MANIFEST_FILE => manifest,
            _ => bytes,
        };
        (name.clone(), Box::new(content) as Box<dyn Read + '_>)
    });
    zip_files(&id, files)
}

/// The standard theme as a ZIP archive for export: a template with every
/// value of the base a theme can set ([`theme::standard_theme`]), under a
/// free id, without files.
pub(super) fn export_standard() -> io::Result<Vec<u8>> {
    let manifest = Manifest {
        api: EXTENSION_API,
        id: TEMPLATE_ID.to_owned(),
        name: TEMPLATE_NAME.to_owned(),
        version: "1.0.0".to_owned(),
        author: None,
        description: Some(
            "The standard look of SlotPilot with every value written out: a template for a \
             theme of one's own."
                .to_owned(),
        ),
        license: None,
        themes: vec![Part::new(
            Kind::Theme.as_str(),
            TEMPLATE_NAME,
            theme::standard_theme(),
        )],
        layouts: Vec::new(),
        certificates: Vec::new(),
        plugins: Vec::new(),
    };
    let json = manifest.to_json().into_bytes();
    zip_files(
        TEMPLATE_ID,
        [(
            MANIFEST_FILE.to_owned(),
            Box::new(json.as_slice()) as Box<dyn Read>,
        )],
    )
}
