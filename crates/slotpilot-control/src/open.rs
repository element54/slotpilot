//! Opening a page in the default browser, or a folder in the file manager,
//! with the system's own program.

use std::ffi::OsStr;
use std::process::{Command, Stdio};

/// The program that opens `target` (an address or a folder) on the system
/// `os`, as `std::env::consts::OS` names it, and what stands before the
/// target.
fn opener(os: &str, folder: bool) -> (&'static str, &'static [&'static str]) {
    match os {
        "windows" if folder => ("explorer", &[]),
        "windows" => ("rundll32", &["url.dll,FileProtocolHandler"]),
        "macos" => ("open", &[]),
        _ => ("xdg-open", &[]),
    }
}

fn run(target: &OsStr, folder: bool) -> Result<(), String> {
    let (program, before) = opener(std::env::consts::OS, folder);
    // The browser may outlive whoever opens it, so it gets none of its
    // streams: they may be pipes to another program.
    let status = Command::new(program)
        .args(before)
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|error| format!("{program}: {error}"))?;
    // Explorer ends with 1 although it opened the folder.
    if status.success() || program == "explorer" {
        Ok(())
    } else {
        Err(format!("{program}: {status}"))
    }
}

/// Opens `url` in the default browser; waits for the program that does, so
/// call it on a thread of its own. The error says what went wrong.
pub fn url(url: &str) -> Result<(), String> {
    run(url.as_ref(), false)
}

/// Opens a folder in the file manager, else as [`url`].
pub fn folder(path: &std::path::Path) -> Result<(), String> {
    run(path.as_os_str(), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_system_opens_with_its_own_program() {
        assert_eq!(opener("linux", false).0, "xdg-open");
        assert_eq!(opener("linux", true).0, "xdg-open");
        assert_eq!(opener("macos", false).0, "open");
        assert_eq!(opener("macos", true).0, "open");
        assert_eq!(
            opener("windows", false),
            ("rundll32", &["url.dll,FileProtocolHandler"][..])
        );
        assert_eq!(opener("windows", true).0, "explorer");
    }
}
