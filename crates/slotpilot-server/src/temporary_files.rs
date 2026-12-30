//! Clears the temporary files that writes cut off left behind out of the
//! data folder, at the start: those of the store and those the server
//! writes itself (`slotpilot_store::temporary_files` tells which are ours).

use std::path::Path;

use slotpilot_store::backup::VOICES_FOLDER;
use slotpilot_store::{TemporaryFiles, remove_temporary_files};

use crate::speech_prepare::PREPARED_LIST_FILE;
use crate::voice_install;

/// Removes them and says in the log how many; returns that.
pub fn clear(data_dir: &Path) -> usize {
    let mut files = TemporaryFiles::in_data_dir(data_dir);
    files.remove_in(data_dir, &[], |name| name == PREPARED_LIST_FILE);
    voice_install::remove_temporary(&data_dir.join(VOICES_FOLDER), &mut files);
    let removed = remove_temporary_files(data_dir) + files.removed();
    if removed > 0 {
        tracing::info!("removed temporary files that writes cut off left behind: {removed}");
    }
    removed
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::path::PathBuf;
    use std::time::SystemTime;

    use slotpilot_store::temporary_files::LEFT_FOR;

    use super::*;

    /// The file `name` in `dir`, last written to two days ago.
    fn old(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        File::create(&path)
            .unwrap()
            .set_modified(SystemTime::now() - 2 * LEFT_FOR)
            .unwrap();
        path
    }

    #[test]
    fn those_of_the_voices_and_the_announcements_go_too() {
        let data = tempfile::tempdir().unwrap();
        let gone = [
            ".speech-prepared.json.aB3dE6.tmp",
            "voices/.upload-aB3dE6.tmp",
            "voices/de/.de_DE-thorsten-high.onnx.aB3dE6.tmp",
            "voices/de/.de_DE-thorsten-high.onnx.json.aB3dE6.tmp",
            // The store's own.
            "photos/.7.png.aB3dE6.tmp",
        ]
        .map(|name| old(data.path(), name));
        let kept = [
            "speech-prepared.json",
            "voices/de/de_DE-thorsten-high.onnx",
            "voices/de/de_DE-thorsten-high.onnx.json",
            "voices/de/.de_DE-thorsten-high.txt.aB3dE6.tmp",
            "voices/de/.upload-aB3dE6.tmp",
            "voices/.de_DE-thorsten-high.onnx.aB3dE6.tmp",
            "voices/my voices/.de_DE-thorsten-high.onnx.aB3dE6.tmp",
            "speech-cache/.speech-prepared.json.aB3dE6.tmp",
        ]
        .map(|name| old(data.path(), name));
        assert_eq!(clear(data.path()), gone.len());
        for path in gone {
            assert!(!path.exists(), "{}", path.display());
        }
        for path in kept {
            assert!(path.exists(), "{}", path.display());
        }
        assert_eq!(clear(data.path()), 0);
    }
}
