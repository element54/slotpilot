//! The tray's command line.

pub const USAGE: &str = "\
SlotPilot in the desktop's tray: starts the service slotpilot-server, shows
how it runs and ends it.

usage:
  slotpilot-tray              start; if it runs already, open race control
  slotpilot-tray --autostart  start at login; if it runs already, do nothing
  slotpilot-tray --quit       end the tray that runs, and its service; waits
                              until it has ended (exit code 1 if it goes on)
  slotpilot-tray --version    show the version
  slotpilot-tray --help       show this text

The service takes the environment variables of slotpilot-server, such as
SLOTPILOT_ADDR and SLOTPILOT_DATA_DIR. Log files are in the folder logs of
the data folder.";

/// What the command line asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    /// Run; `autostart` if the system started it at login.
    Run {
        autostart: bool,
    },
    Quit,
    Version,
    Help,
}

/// Reads the arguments after the program name.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Task, String> {
    // Older versions of macOS start apps with such an argument.
    let mut args = args.into_iter().filter(|arg| !arg.starts_with("-psn_"));
    let task = match args.next().as_deref() {
        None => Task::Run { autostart: false },
        Some("--autostart") => Task::Run { autostart: true },
        Some("--quit") => Task::Quit,
        Some("--version" | "-V") => Task::Version,
        Some("--help" | "-h" | "help") => Task::Help,
        Some(other) => return Err(format!("unknown argument: {other}")),
    };
    match args.next() {
        None => Ok(task),
        Some(extra) => Err(format!("unexpected argument: {extra}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_str(args: &[&str]) -> Result<Task, String> {
        parse(args.iter().map(|arg| arg.to_string()))
    }

    #[test]
    fn one_task_at_a_time() {
        assert_eq!(parse_str(&[]), Ok(Task::Run { autostart: false }));
        assert_eq!(
            parse_str(&["--autostart"]),
            Ok(Task::Run { autostart: true })
        );
        assert_eq!(parse_str(&["--quit"]), Ok(Task::Quit));
        assert_eq!(parse_str(&["--help"]), Ok(Task::Help));
        assert_eq!(parse_str(&["--version"]), Ok(Task::Version));
        assert_eq!(
            parse_str(&["-psn_0_1234"]),
            Ok(Task::Run { autostart: false })
        );
        assert!(parse_str(&["--faster"]).is_err());
        assert!(parse_str(&["--quit", "--autostart"]).is_err());
    }
}
