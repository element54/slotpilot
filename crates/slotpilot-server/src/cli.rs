//! The command line: without arguments the service starts; tasks for the
//! service machine are subcommands.

use std::path::PathBuf;

pub const USAGE: &str = "\
usage:
  slotpilot-server [-v] [--controller-log <folder>]  start the service
  slotpilot-server reset-password <username>         give a user a new random password
  slotpilot-server help                              show this text

options:
  -v, --verbose  log more on the console: -v what happens, -vv details,
                 -vvv everything; warnings and errors are always shown.
                 RUST_LOG (e.g. slotpilot_server=debug) overrides it
  --controller-log <folder>
                 write everything said with the track controller (bytes
                 and what became of them) to a new file in <folder>";

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cli {
    pub command: Command,
    /// How often `-v` was given.
    pub verbosity: u8,
    /// The folder for the controller log, if one is wanted.
    pub controller_log: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Serve,
    /// Give the user a new random password and print it. Does not start
    /// the service.
    ResetPassword {
        name: String,
    },
    Help,
}

const CONTROLLER_LOG: &str = "--controller-log";

/// Reads the arguments after the program name. Options may stand
/// anywhere; `-v` also repeated as `-vv`.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Cli, String> {
    let mut verbosity: u8 = 0;
    let mut controller_log = None;
    let mut words = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "--verbose" {
            verbosity = verbosity.saturating_add(1);
        } else if let Some(flags) = arg.strip_prefix('-')
            && !flags.is_empty()
            && flags.chars().all(|flag| flag == 'v')
        {
            verbosity = verbosity.saturating_add(u8::try_from(flags.len()).unwrap_or(u8::MAX));
        } else if arg == CONTROLLER_LOG || arg.starts_with("--controller-log=") {
            let folder = match arg.strip_prefix("--controller-log=") {
                Some(folder) => folder.to_owned(),
                None => args.next().unwrap_or_default(),
            };
            if folder.is_empty() {
                return Err(format!("{CONTROLLER_LOG} needs a folder"));
            }
            if controller_log.replace(PathBuf::from(folder)).is_some() {
                return Err(format!("{CONTROLLER_LOG} given twice"));
            }
        } else {
            words.push(arg);
        }
    }
    let mut words = words.into_iter();
    let command = match words.next().as_deref() {
        None => Command::Serve,
        Some("reset-password") => match words.next() {
            Some(name) => Command::ResetPassword { name },
            None => return Err("reset-password needs a user name".into()),
        },
        Some("help" | "--help" | "-h") => Command::Help,
        Some(other) if other.starts_with('-') => return Err(format!("unknown option: {other}")),
        Some(other) => return Err(format!("unknown command: {other}")),
    };
    if let Some(extra) = words.next() {
        return Err(format!("unexpected argument: {extra}"));
    }
    if controller_log.is_some() && command != Command::Serve {
        return Err(format!("{CONTROLLER_LOG} is only for starting the service"));
    }
    Ok(Cli {
        command,
        verbosity,
        controller_log,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_str(args: &[&str]) -> Result<Cli, String> {
        parse(args.iter().map(|arg| arg.to_string()))
    }

    fn command(args: &[&str]) -> Result<Command, String> {
        parse_str(args).map(|cli| cli.command)
    }

    #[test]
    fn no_arguments_start_the_service() {
        assert_eq!(command(&[]), Ok(Command::Serve));
    }

    #[test]
    fn reset_password_takes_a_user_name() {
        assert_eq!(
            command(&["reset-password", "Anna"]),
            Ok(Command::ResetPassword {
                name: "Anna".into()
            })
        );
        assert!(parse_str(&["reset-password"]).is_err());
        assert!(parse_str(&["reset-password", "Anna", "Bert"]).is_err());
    }

    fn verbosity(args: &[&str]) -> Result<u8, String> {
        parse_str(args).map(|cli| cli.verbosity)
    }

    #[test]
    fn verbose_flags_count_anywhere() {
        assert_eq!(verbosity(&[]), Ok(0));
        assert_eq!(verbosity(&["-v"]), Ok(1));
        assert_eq!(verbosity(&["-vv"]), Ok(2));
        assert_eq!(verbosity(&["-v", "--verbose", "-v"]), Ok(3));
        assert_eq!(verbosity(&["reset-password", "-v", "Anna"]), Ok(1));
        assert_eq!(
            parse_str(&["-vvv", "reset-password", "Anna"]).map(|cli| cli.command),
            Ok(Command::ResetPassword {
                name: "Anna".into()
            })
        );
        assert!(parse_str(&["-vx"]).is_err());
        assert!(parse_str(&["-x"]).is_err());
    }

    #[test]
    fn the_controller_log_takes_a_folder() {
        assert_eq!(parse_str(&[]).unwrap().controller_log, None);
        assert_eq!(
            parse_str(&["--controller-log", "logs"])
                .unwrap()
                .controller_log,
            Some(PathBuf::from("logs"))
        );
        assert_eq!(
            parse_str(&["-v", "--controller-log=race logs"]).unwrap(),
            Cli {
                command: Command::Serve,
                verbosity: 1,
                controller_log: Some(PathBuf::from("race logs")),
            }
        );
        assert!(parse_str(&["--controller-log"]).is_err());
        assert!(parse_str(&["--controller-log="]).is_err());
        assert!(parse_str(&["--controller-log", "a", "--controller-log", "b"]).is_err());
        // Only the service talks to a controller.
        assert!(parse_str(&["reset-password", "Anna", "--controller-log", "logs"]).is_err());
    }

    #[test]
    fn help_and_unknown_commands() {
        assert_eq!(command(&["--help"]), Ok(Command::Help));
        assert_eq!(command(&["help"]), Ok(Command::Help));
        assert!(parse_str(&["serve-faster"]).is_err());
    }
}
