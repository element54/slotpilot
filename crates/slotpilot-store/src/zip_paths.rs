//! Paths of the entries of a ZIP archive that is unpacked into a folder:
//! shared by restoring a backup and importing an extension package.

use std::path::{Component, Path, PathBuf};

/// The entry's path, if it stays inside the folder it is unpacked to: made
/// of plain names only (no root, no `..`, not empty), and not a link.
/// `enclosed` is what the ZIP reader made of the entry's name
/// (`ZipFile::enclosed_name`), `link` whether the entry is a symbolic link.
pub(crate) fn safe_path(enclosed: Option<&Path>, link: bool) -> Option<PathBuf> {
    let path = enclosed?;
    let plain = path
        .components()
        .all(|component| matches!(component, Component::Normal(_)));
    (!link && plain && !path.as_os_str().is_empty()).then(|| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_relative_paths_are_safe() {
        assert_eq!(
            safe_path(Some(Path::new("photos/1.png")), false),
            Some(PathBuf::from("photos/1.png"))
        );
    }

    #[test]
    fn links_roots_parents_and_nothing_are_not() {
        assert_eq!(safe_path(Some(Path::new("photos/1.png")), true), None);
        assert_eq!(safe_path(Some(Path::new("/etc/passwd")), false), None);
        assert_eq!(safe_path(Some(Path::new("a/../b")), false), None);
        assert_eq!(safe_path(Some(Path::new("")), false), None);
        assert_eq!(safe_path(None, false), None);
    }
}
