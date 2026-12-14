//! Starting the tray when the user logs in, the usual way of each system
//! and for this user only: a desktop entry in the autostart folder (Linux),
//! a launch agent (macOS) or a value in the registry's `Run` key (Windows).

#[cfg(any(test, not(windows)))]
use std::path::Path;
use std::path::PathBuf;

/// The tray's program as the next login finds it: an AppImage itself, not
/// the program in it, which is at another place each time. `exe` is the
/// running program, `appimage` and `appdir` the variables `APPIMAGE` and
/// `APPDIR`; they count only if the program comes from that AppImage, since
/// a terminal that is one hands them on too.
#[cfg(any(test, target_os = "linux"))]
pub fn lasting_program(exe: &Path, appimage: Option<&Path>, appdir: Option<&Path>) -> PathBuf {
    match (appimage, appdir) {
        (Some(image), Some(dir)) if image.is_absolute() && exe.starts_with(dir) => {
            image.to_path_buf()
        }
        _ => exe.to_path_buf(),
    }
}

/// Whether macOS runs the app from a random place, as it does with one
/// opened right where it was downloaded; that place is gone at the next
/// login.
#[cfg(any(test, target_os = "macos"))]
fn is_translocated(program: &Path) -> bool {
    program
        .components()
        .any(|part| part.as_os_str() == "AppTranslocation")
}

/// Why autostart could not be changed.
#[derive(Debug)]
pub enum AutostartError {
    /// The app has to be moved first ([`is_translocated`]).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    MoveFirst,
    Failed(String),
}

#[cfg(any(test, target_os = "linux"))]
mod desktop_entry {
    //! <https://specifications.freedesktop.org/autostart-spec/> and
    //! <https://specifications.freedesktop.org/desktop-entry-spec/>

    use std::path::Path;

    #[cfg(target_os = "linux")]
    pub const FILE: &str = "slotpilot-tray.desktop";

    /// A program as an argument of `Exec`: quoted, then escaped as any
    /// string of the file.
    fn quoted(program: &str) -> String {
        let mut quoted = String::from("\"");
        for c in program.chars() {
            match c {
                '"' | '`' | '$' | '\\' => quoted.extend(['\\', c]),
                '%' => quoted.push_str("%%"),
                c => quoted.push(c),
            }
        }
        quoted.push('"');
        quoted.replace('\\', "\\\\")
    }

    pub fn contents(program: &Path) -> String {
        let program = program.to_string_lossy();
        // `TryExec`: an entry left behind by a program since removed does
        // nothing.
        format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=SlotPilot\n\
             Comment=Race management for slot-car tracks\n\
             Comment[de]=Rennverwaltung für Slotcar-Bahnen\n\
             Exec={} --autostart\n\
             TryExec={}\n\
             Icon=slotpilot\n\
             Terminal=false\n\
             X-GNOME-Autostart-enabled=true\n",
            quoted(&program),
            program.replace('\\', "\\\\"),
        )
    }

    /// Whether an entry with these contents starts the program; desktops
    /// switch one off without deleting it.
    pub fn is_on(contents: &str) -> bool {
        !contents.lines().any(|line| {
            let line: String = line.split_whitespace().collect();
            line == "Hidden=true" || line == "X-GNOME-Autostart-enabled=false"
        })
    }

    /// The program an entry starts.
    pub fn program(contents: &str) -> Option<String> {
        let line = contents
            .lines()
            .find_map(|line| line.strip_prefix("TryExec="))?;
        Some(line.replace("\\\\", "\\"))
    }
}

#[cfg(any(test, target_os = "macos"))]
mod launch_agent {
    //! `man launchd.plist`

    use std::path::Path;

    /// The label, also the app's bundle identifier.
    pub const LABEL: &str = "io.github.element54.slotpilot";

    fn escaped(text: &str) -> String {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }

    fn unescaped(text: &str) -> String {
        text.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&")
    }

    pub fn contents(program: &Path) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
             \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n\
             <dict>\n\
             \t<key>Label</key>\n\
             \t<string>{LABEL}</string>\n\
             \t<key>ProgramArguments</key>\n\
             \t<array>\n\
             \t\t<string>{}</string>\n\
             \t\t<string>--autostart</string>\n\
             \t</array>\n\
             \t<key>RunAtLoad</key>\n\
             \t<true/>\n\
             \t<key>ProcessType</key>\n\
             \t<string>Interactive</string>\n\
             \t<key>LimitLoadToSessionType</key>\n\
             \t<string>Aqua</string>\n\
             </dict>\n\
             </plist>\n",
            escaped(&program.to_string_lossy())
        )
    }

    /// The program an agent starts.
    pub fn program(contents: &str) -> Option<String> {
        let rest = contents.split_once("<array>")?.1;
        let rest = rest.split_once("<string>")?.1;
        Some(unescaped(rest.split_once("</string>")?.0))
    }
}

#[cfg(any(test, windows))]
mod run_key {
    use std::path::Path;

    /// The value's name in the `Run` key.
    #[cfg(windows)]
    pub const VALUE: &str = "SlotPilot";

    /// The command line kept in the registry.
    pub fn command(program: &Path) -> String {
        format!("\"{}\" --autostart", program.display())
    }

    /// The program in such a command line.
    pub fn program(command: &str) -> Option<&str> {
        Some(command.strip_prefix('"')?.split_once('"')?.0)
    }

    /// Whether the system starts it: the settings and the task manager
    /// switch an entry off with a value of their own, whose first byte is
    /// odd.
    pub fn is_approved(approved: Option<&[u8]>) -> bool {
        approved
            .and_then(|bytes| bytes.first())
            .is_none_or(|first| first % 2 == 0)
    }
}

/// Autostart of `program`.
#[derive(Debug)]
pub struct Autostart {
    program: PathBuf,
    #[cfg(not(windows))]
    file: PathBuf,
    /// The key that holds `Run` and `StartupApproved`, below the user's.
    #[cfg(windows)]
    run: String,
    #[cfg(windows)]
    approved: String,
}

#[cfg(not(windows))]
impl Autostart {
    /// For this user, whose configuration folder is `config` (Linux) or
    /// whose home folder is `home` (macOS).
    #[cfg(target_os = "linux")]
    pub fn new(program: PathBuf, config: &Path) -> Autostart {
        let file = config.join("autostart").join(desktop_entry::FILE);
        Autostart { program, file }
    }

    #[cfg(target_os = "macos")]
    pub fn new(program: PathBuf, home: &Path) -> Autostart {
        let file = home
            .join("Library/LaunchAgents")
            .join(format!("{}.plist", launch_agent::LABEL));
        Autostart { program, file }
    }

    fn read(&self) -> Option<String> {
        std::fs::read_to_string(&self.file).ok()
    }

    #[cfg(target_os = "linux")]
    pub fn is_on(&self) -> bool {
        self.read()
            .is_some_and(|contents| desktop_entry::is_on(&contents))
    }

    #[cfg(target_os = "macos")]
    pub fn is_on(&self) -> bool {
        self.read().is_some()
    }

    /// The program started at login, if any.
    fn started(&self) -> Option<PathBuf> {
        let contents = self.read()?;
        #[cfg(target_os = "linux")]
        let program = desktop_entry::program(&contents);
        #[cfg(target_os = "macos")]
        let program = launch_agent::program(&contents);
        program.map(PathBuf::from)
    }

    fn write(&self) -> Result<(), AutostartError> {
        #[cfg(target_os = "linux")]
        let contents = desktop_entry::contents(&self.program);
        #[cfg(target_os = "macos")]
        let contents = {
            if is_translocated(&self.program) {
                return Err(AutostartError::MoveFirst);
            }
            launch_agent::contents(&self.program)
        };
        self.file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&self.file, contents))
            .map_err(|error| self.failed(&error))
    }

    fn remove(&self) -> Result<(), AutostartError> {
        match std::fs::remove_file(&self.file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(self.failed(&error)),
            _ => Ok(()),
        }
    }

    fn failed(&self, error: &std::io::Error) -> AutostartError {
        AutostartError::Failed(format!("{}: {error}", self.file.display()))
    }
}

#[cfg(windows)]
impl Autostart {
    /// For this user.
    pub fn new(program: PathBuf) -> Autostart {
        Autostart::in_key(program, r"Software\Microsoft\Windows\CurrentVersion")
    }

    /// With the keys below `key`, for tests.
    fn in_key(program: PathBuf, key: &str) -> Autostart {
        Autostart {
            program,
            run: format!(r"{key}\Run"),
            approved: format!(r"{key}\Explorer\StartupApproved\Run"),
        }
    }

    fn command(&self) -> Option<String> {
        windows_registry::CURRENT_USER
            .open(&self.run)
            .and_then(|key| key.get_string(run_key::VALUE))
            .ok()
    }

    pub fn is_on(&self) -> bool {
        let approved = windows_registry::CURRENT_USER
            .open(&self.approved)
            .and_then(|key| key.get_value(run_key::VALUE))
            .ok();
        self.command().is_some() && run_key::is_approved(approved.as_deref())
    }

    fn started(&self) -> Option<PathBuf> {
        Some(run_key::program(&self.command()?)?.into())
    }

    fn write(&self) -> Result<(), AutostartError> {
        windows_registry::CURRENT_USER
            .create(&self.run)
            .and_then(|key| key.set_string(run_key::VALUE, run_key::command(&self.program)))
            .map_err(|error| AutostartError::Failed(error.to_string()))?;
        // Switched off in the settings before: the menu switches it on.
        self.forget_approval();
        Ok(())
    }

    fn remove(&self) -> Result<(), AutostartError> {
        if self.command().is_some() {
            windows_registry::CURRENT_USER
                .create(&self.run)
                .and_then(|key| key.remove_value(run_key::VALUE))
                .map_err(|error| AutostartError::Failed(error.to_string()))?;
        }
        self.forget_approval();
        Ok(())
    }

    fn forget_approval(&self) {
        // Mostly there is none.
        let _ = windows_registry::CURRENT_USER
            .options()
            .read()
            .write()
            .open(&self.approved)
            .and_then(|key| key.remove_value(run_key::VALUE));
    }
}

impl Autostart {
    pub fn set(&self, on: bool) -> Result<(), AutostartError> {
        if on { self.write() } else { self.remove() }
    }

    /// Writes an entry that is on anew if the program it starts is gone,
    /// e.g. an AppImage replaced by one of a newer version.
    pub fn refresh(&self) {
        if self.is_on()
            && let Some(started) = self.started()
            && started != self.program
            && !started.exists()
        {
            match self.write() {
                Ok(()) => tracing::info!("autostart now starts {}", self.program.display()),
                Err(error) => tracing::warn!("cannot renew autostart: {error:?}"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_appimage_starts_by_its_own_file() {
        let program = |exe: &str, image: Option<&str>, dir: Option<&str>| {
            lasting_program(Path::new(exe), image.map(Path::new), dir.map(Path::new))
        };
        let mounted = "/tmp/.mount_SlotPiAbC/usr/bin/slotpilot-tray";
        #[cfg(unix)]
        assert_eq!(
            program(
                mounted,
                Some("/home/anna/SlotPilot.AppImage"),
                Some("/tmp/.mount_SlotPiAbC")
            ),
            Path::new("/home/anna/SlotPilot.AppImage")
        );
        // Started from a terminal that is an AppImage itself.
        assert_eq!(
            program(
                "/usr/bin/slotpilot-tray",
                Some("/home/anna/Terminal.AppImage"),
                Some("/tmp/.mount_TermAbC")
            ),
            Path::new("/usr/bin/slotpilot-tray")
        );
        assert_eq!(program(mounted, None, None), Path::new(mounted));
    }

    #[test]
    fn the_desktop_entry_quotes_the_program() {
        let contents = desktop_entry::contents(Path::new("/home/anna/My $lots 100%/SlotPilot"));
        assert!(
            contents.contains("\nExec=\"/home/anna/My \\\\$lots 100%%/SlotPilot\" --autostart\n"),
            "{contents}"
        );
        assert!(contents.contains("\nTryExec=/home/anna/My $lots 100%/SlotPilot\n"));
        assert!(contents.starts_with("[Desktop Entry]\nType=Application\n"));
        assert_eq!(
            desktop_entry::program(&contents).as_deref(),
            Some("/home/anna/My $lots 100%/SlotPilot")
        );
    }

    #[test]
    fn desktops_switch_an_entry_off_in_it() {
        let contents = desktop_entry::contents(Path::new("/usr/bin/slotpilot-tray"));
        assert!(desktop_entry::is_on(&contents));
        assert!(!desktop_entry::is_on(&format!("{contents}Hidden=true\n")));
        assert!(!desktop_entry::is_on(&contents.replace(
            "X-GNOME-Autostart-enabled=true",
            "X-GNOME-Autostart-enabled=false"
        )));
    }

    #[test]
    fn the_launch_agent_names_the_program() {
        let program = "/Applications/Slot & Pilot.app/Contents/MacOS/slotpilot-tray";
        let contents = launch_agent::contents(Path::new(program));
        assert!(contents.contains("<string>io.github.element54.slotpilot</string>"));
        assert!(contents.contains("<string>/Applications/Slot &amp; Pilot.app/"));
        assert!(contents.contains("<key>RunAtLoad</key>\n\t<true/>"));
        assert_eq!(launch_agent::program(&contents).as_deref(), Some(program));
    }

    #[test]
    fn macos_runs_downloaded_apps_from_elsewhere() {
        assert!(is_translocated(Path::new(
            "/private/var/folders/x/T/AppTranslocation/1234/d/SlotPilot.app/Contents/MacOS/x"
        )));
        assert!(!is_translocated(Path::new(
            "/Applications/SlotPilot.app/Contents/MacOS/x"
        )));
    }

    #[test]
    fn the_registry_holds_a_quoted_command() {
        let command = run_key::command(Path::new(r"C:\Slot Pilot\slotpilot-tray.exe"));
        assert_eq!(command, r#""C:\Slot Pilot\slotpilot-tray.exe" --autostart"#);
        assert_eq!(
            run_key::program(&command),
            Some(r"C:\Slot Pilot\slotpilot-tray.exe")
        );
        assert!(run_key::is_approved(None));
        assert!(run_key::is_approved(Some(&[2, 0, 0])));
        assert!(!run_key::is_approved(Some(&[3, 0, 0])));
    }

    /// Switches it on and off and renews an entry of a program that is gone.
    fn switches(old: &Autostart, new: &Autostart) {
        assert!(!new.is_on());
        new.set(false).unwrap();
        old.set(true).unwrap();
        assert!(old.is_on() && new.is_on());
        assert_eq!(new.started().as_ref(), Some(&old.program));
        new.refresh();
        assert_eq!(new.started().as_ref(), Some(&new.program));
        // A program that is still there keeps its entry.
        old.refresh();
        assert_eq!(new.started().as_ref(), Some(&new.program));
        new.set(false).unwrap();
        assert!(!new.is_on());
    }

    #[cfg(not(windows))]
    #[test]
    fn it_is_a_file_of_the_user() {
        let folder = tempfile::tempdir().unwrap();
        let here = std::env::current_exe().unwrap();
        switches(
            &Autostart::new("/gone/slotpilot-tray".into(), folder.path()),
            &Autostart::new(here, folder.path()),
        );
    }

    #[cfg(windows)]
    #[test]
    fn it_is_a_value_in_the_registry() {
        let key = format!(r"Software\SlotPilot-Test-{}", std::process::id());
        let here = std::env::current_exe().unwrap();
        let old = Autostart::in_key(r"C:\gone\slotpilot-tray.exe".into(), &key);
        let new = Autostart::in_key(here, &key);
        switches(&old, &new);
        // Switched off in the task manager, then on in the menu.
        new.set(true).unwrap();
        windows_registry::CURRENT_USER
            .create(&new.approved)
            .unwrap()
            .set_bytes(run_key::VALUE, windows_registry::Type::Bytes, &[3, 0, 0, 0])
            .unwrap();
        assert!(!new.is_on());
        new.set(true).unwrap();
        assert!(new.is_on());
        windows_registry::CURRENT_USER.remove_tree(&key).unwrap();
    }
}
